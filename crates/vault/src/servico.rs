//! Módulo nativo de segredos (`ServicoSegredos`), adaptador `CofreSegredos`, alça de controle
//! do app (`AlcaSegredos`) e fábrica (`FabricaSegredos`).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard, Weak};
use std::time::Duration;

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::compartilhado::ExecutorTools;
use ai_ecosystem_core::cripto::{bytes_aleatorios, Chave};
use ai_ecosystem_core::erros::{ErroNucleo, Resultado};
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{
    ContextoChamadaNativa, ContextoModulo, FabricaModulo, ModuloNativo,
};
use ai_ecosystem_core::porteiro::{Aprovacoes, DecisaoAprovacao, PedidoAprovacao};
use ai_ecosystem_core::redacao::Redator as RedatorCore;
use ai_ecosystem_core::segredos::{
    CofreSegredos, MetadadosSegredo, PedidoHttpInterno, RespostaHttpInterna,
};
use serde::Serialize;
use serde_json::{json, Value};
use zeroize::{Zeroize, Zeroizing};

use crate::agrupamentos::{
    Agrupamento, AgrupamentoResumo, AlteracaoAgrupamento, DefinicaoTipo, NovoAgrupamento,
    NovoTipoAgrupamento, Sensibilidade,
};
use crate::catalogo_api::CatalogoApi;
use crate::cofre::CofreArquivo;
use crate::erros::ResultadoSegredos;
use crate::execucao_api::executar_tool_api;
use crate::exportacao::{
    analisar_referencias, exportar_nota, gerar_previa_pdf, resolver_para_previa, ErroExportacao,
    ItemPrevia, PedidoExportacao, ReferenciaDaNota, ResultadoExportacao, ResultadoPreviaPdf,
};
use crate::hosts::validar_padrao;
use crate::http::{executar_http_request, executar_interno_com_uso, resultado_mcp, Aprovador};
use crate::importacao::{importar_do_plugin, plugin_tem_cofre, RelatorioImportacao};
use crate::modelo::{
    AlteracaoSegredo, AlteracaoValor, Aprovacao, NovoSegredo, NovoValor, Segredo, SegredoResumo,
    TipoSegredo, Valor, ValorResumo, ValorSecreto,
};
use crate::pedidos::{PedidoSegredo, PedidosSegredo, RespostaPedido, ESPERA_PEDIDO_SEGREDO};
use crate::placeholders::{
    contar_tentativas, encontrar, resolver, resolver_valor, tem_texto_tipo_placeholder,
    TipoPlaceholder,
};
use crate::rascunho_email::{
    preparar_rascunho, resultado as resultado_rascunho, ErroRascunho, PedidoRascunho,
    ResultadoRascunho,
};
use crate::redator::{Redator, MASCARA_INSPECTOR, MASCARA_PADRAO};
use crate::substituicao::{
    gravar_documento_em_claro, gravar_documento_protegido, preparar_documento, ErroSubstituicao,
    OrigemPreenchimento, PedidoPreenchimento, PreparoDocumento, ResultadoPreenchimento,
};
use crate::tools::{
    chamar_guia, chamar_listar_agrupamentos, chamar_listar_segredos, definicoes_nativas,
    resultado_preenchimento_mcp, resultado_rascunho_mcp, texto_mcp, validar_pedido_criacao,
    validar_pedido_preenchimento, validar_pedido_rascunho,
};
use crate::MODULO;

/// Estado do módulo de segredos exposto para a interface do app (`serde` em `snake_case`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EstadoSegredos {
    pub aberto: bool,
    pub erro: Option<String>,
    pub segredos: usize,
    pub valores: usize,
    pub agrupamentos: usize,
    pub pacotes: usize,
    pub tools_api: usize,
    pub instancias: usize,
    pub plugin_tem_cofre: bool,
    pub codigo_pendente: bool,
}

fn travar<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn ler<T>(trava: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    trava.read().unwrap_or_else(|e| e.into_inner())
}

fn escrever<T>(trava: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    trava.write().unwrap_or_else(|e| e.into_inner())
}

fn agora_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn id_curto_hex() -> String {
    hex::encode(bytes_aleatorios(4))
}

fn tipo_segredo_texto(tipo: TipoSegredo) -> &'static str {
    match tipo {
        TipoSegredo::Token => "token",
        TipoSegredo::Basic => "basic",
        TipoSegredo::Bearer => "bearer",
        TipoSegredo::Header => "header",
        TipoSegredo::Env => "env",
    }
}

fn sanitizar_nome_adotado(bruto: &str) -> String {
    let maiusculo = bruto.trim().to_ascii_uppercase();
    let mut normalizado = String::with_capacity(maiusculo.len());
    let mut ultimo_sublinhado = false;
    for c in maiusculo.chars() {
        if c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' {
            normalizado.push(c);
            ultimo_sublinhado = false;
        } else if !ultimo_sublinhado {
            normalizado.push('_');
            ultimo_sublinhado = true;
        }
    }
    let limpo = normalizado.trim_matches('_');
    if limpo.is_empty() {
        return "ADOPTED_SECRET".to_string();
    }
    let com_inicio = if limpo.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
        limpo.to_string()
    } else {
        format!("SECRET_{limpo}")
    };
    let candidato: String = com_inicio.chars().take(60).collect();
    if crate::modelo::validar_nome(&candidato).is_ok() {
        candidato
    } else {
        "ADOPTED_SECRET".to_string()
    }
}

/// Entrega de documento preenchido e cifrado em `.7z`, cuja senha fica apenas em memória
/// até ser exibida ao usuário, descartada ou o cofre ser travado.
#[derive(Clone)]
pub struct EntregaDocumento {
    pub id: String,
    pub caminho_7z: String,
    pub nome_arquivo: String,
    pub formato: String,
    pub trocadas: usize,
    pub chaves_usadas: Vec<String>,
    pub criado_em: String,
    pub senha: Zeroizing<String>,
}

impl std::fmt::Debug for EntregaDocumento {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntregaDocumento")
            .field("id", &self.id)
            .field("caminho_7z", &self.caminho_7z)
            .field("nome_arquivo", &self.nome_arquivo)
            .field("formato", &self.formato)
            .field("trocadas", &self.trocadas)
            .field("chaves_usadas", &self.chaves_usadas)
            .field("criado_em", &self.criado_em)
            .field("senha", &"***")
            .finish()
    }
}

/// Callback opcional chamado quando um novo documento protegido é adicionado à fila em memória.
pub type AvisoEntregaDocumento = Arc<dyn Fn(&EntregaDocumento) + Send + Sync>;

/// Alça mantida pelo app para acessar o serviço aberto, ler uma única vez o código de
/// recuperação gerado na criação e responder pedidos de criação pela interface.
pub struct AlcaSegredos {
    servico: RwLock<Option<Arc<ServicoSegredos>>>,
    codigo_pendente: Arc<Mutex<Option<Zeroizing<String>>>>,
    pedidos: Arc<PedidosSegredo>,
    aviso_entregas: Arc<Mutex<Option<AvisoEntregaDocumento>>>,
}

impl AlcaSegredos {
    /// Cria uma alça vazia pronta para ser entregue à [`FabricaSegredos`].
    pub fn nova() -> Arc<Self> {
        Arc::new(Self {
            servico: RwLock::new(None),
            codigo_pendente: Arc::new(Mutex::new(None)),
            pedidos: PedidosSegredo::nova(),
            aviso_entregas: Arc::new(Mutex::new(None)),
        })
    }

    /// Devolve o serviço de segredos aberto, se o cofre estiver destravado.
    pub fn servico(&self) -> Option<Arc<ServicoSegredos>> {
        ler(&self.servico).clone()
    }

    /// Lê o código de recuperação pendente sem consumi-lo (idempotente até a confirmação explícita).
    pub fn codigo_pendente(&self) -> Option<Zeroizing<String>> {
        travar(&self.codigo_pendente).clone()
    }

    /// Confirma que o usuário guardou o código de recuperação e o remove da memória.
    /// Devolve `true` se havia um código pendente.
    pub fn confirmar_codigo_pendente(&self) -> bool {
        travar(&self.codigo_pendente).take().is_some()
    }

    /// Retira e devolve o código de recuperação recém-criado (sai uma única vez, nunca é logado).
    pub fn tirar_codigo_pendente(&self) -> Option<Zeroizing<String>> {
        travar(&self.codigo_pendente).take()
    }

    /// Fila de pedidos de criação aberta por `env_criar_secret`.
    pub fn pedidos(&self) -> Arc<PedidosSegredo> {
        Arc::clone(&self.pedidos)
    }

    /// Define (ou remove) o callback notificado quando um novo `.7z` protegido entra na fila em memória.
    pub fn definir_aviso_entrega(&self, aviso: Option<AvisoEntregaDocumento>) {
        *travar(&self.aviso_entregas) = aviso;
    }

    /// Solta o serviço (ex.: ao travar o app) e cancela todos os pedidos de criação pendentes.
    pub fn limpar(&self) {
        let anterior = escrever(&self.servico).take();
        if let Some(servico) = anterior {
            servico.marcar_travado();
        }
        self.pedidos.cancelar_todos();
    }
}

/// Serviço ativo do módulo `environment-variables`.
pub struct ServicoSegredos {
    cofre: Arc<RwLock<CofreArquivo>>,
    catalogo: RwLock<Arc<CatalogoApi>>,
    pacotes: RwLock<Arc<Vec<crate::pacotes::Pacote>>>,
    /// Resumo do catálogo já serializado em JSON para a tela (AIE-52). Montar o resumo redige
    /// milhares de descrições; o cache evita refazer isso a cada abertura das telas.
    resumo_catalogo: Mutex<Option<Arc<String>>>,
    /// Marcado quando um `.db` ou uma nota do cofre muda: a tela mostra o cache e pede a
    /// recarga em segundo plano.
    catalogo_desatualizado: AtomicBool,
    pasta_cofre: PathBuf,
    pasta_dados: PathBuf,
    aprovacoes: Option<Arc<Aprovacoes>>,
    espera_aprovacao: Duration,
    pedidos: Arc<PedidosSegredo>,
    codigo_pendente: Arc<Mutex<Option<Zeroizing<String>>>>,
    entregas_documentos: Mutex<Vec<EntregaDocumento>>,
    aviso_entregas: Arc<Mutex<Option<AvisoEntregaDocumento>>>,
    vistas: Mutex<BTreeMap<String, BTreeSet<String>>>,
    redator_atual: Arc<RwLock<Redator>>,
    redator_inspector: RwLock<Redator>,
    aberto: AtomicBool,
    auto_ref: Weak<Self>,
}

fn erro_cofre_travado() -> Value {
    resultado_mcp(
        json!({
            "ok": false,
            "error": {
                "code": "vault_locked",
                "message": "O cofre de segredos está travado. Destrave o app para executar tools de API."
            }
        }),
        true,
    )
}

fn erro_cofre_travado_agrupamentos() -> Value {
    resultado_mcp(
        json!({
            "ok": false,
            "error": {
                "code": "vault_locked",
                "message": "O cofre de segredos está travado. Destrave os segredos no app para listar os agrupamentos."
            }
        }),
        true,
    )
}

fn erro_cofre_travado_documentos() -> Value {
    resultado_preenchimento_mcp(Err(ErroSubstituicao::CofreTravado))
}

impl ServicoSegredos {
    fn esta_aberto(&self) -> bool {
        self.aberto.load(Ordering::SeqCst)
    }

    fn marcar_travado(&self) {
        self.aberto.store(false, Ordering::SeqCst);
        self.limpar_entregas_documentos();
    }

    fn limpar_entregas_documentos(&self) {
        let mut antigas = std::mem::take(&mut *travar(&self.entregas_documentos));
        for entrega in &mut antigas {
            entrega.senha.zeroize();
        }
    }

    /// Define (ou remove) o callback notificado quando um documento preenchido entra na fila em memória.
    pub fn definir_aviso_entrega(&self, aviso: Option<AvisoEntregaDocumento>) {
        *travar(&self.aviso_entregas) = aviso;
    }

    fn resolver_caminho_pedido(&self, caminho: &std::path::Path) -> PathBuf {
        if caminho.is_absolute() {
            caminho.to_path_buf()
        } else {
            self.pasta_cofre.join(caminho)
        }
    }

    /// Preenche um modelo de documento (ou executa `dry_run`) com os agrupamentos do cofre.
    /// Com `proteger: true`, grava em `.7z` AES-256 com senha aleatória mantida apenas na fila
    /// em memória; com `proteger: false` (uso interno da UI), grava diretamente no destino.
    pub fn preencher_documento(
        &self,
        pedido: &PedidoPreenchimento,
    ) -> Result<ResultadoPreenchimento, ErroSubstituicao> {
        if !self.esta_aberto() {
            return Err(ErroSubstituicao::CofreTravado);
        }

        let origem_resolvida = match &pedido.origem {
            OrigemPreenchimento::Arquivo(p) => {
                OrigemPreenchimento::Arquivo(self.resolver_caminho_pedido(p))
            }
            OrigemPreenchimento::Conteudo { .. } => pedido.origem.clone(),
        };

        let pedido_resolvido = PedidoPreenchimento {
            origem: origem_resolvida,
            nome_arquivo: pedido.nome_arquivo.clone(),
            destino: self.resolver_caminho_pedido(&pedido.destino),
            formato_saida: pedido.formato_saida.clone(),
            sobrescrever: pedido.sobrescrever,
            dry_run: pedido.dry_run,
            proteger: pedido.proteger,
        };
        let agrupamentos = self.copiar_agrupamentos();

        match preparar_documento(&pedido_resolvido, &agrupamentos)? {
            PreparoDocumento::DryRun(analise) => Ok(ResultadoPreenchimento {
                dry_run: true,
                caminho: None,
                formato: analise.formato.extensao().to_string(),
                protegido: false,
                trocadas: 0,
                chaves_usadas: analise.chaves_usadas,
                total_referencias: analise.total_referencias,
            }),
            PreparoDocumento::Pronto(preparado) => {
                if !self.esta_aberto() {
                    return Err(ErroSubstituicao::CofreTravado);
                }
                if preparado.proteger {
                    let (resultado, senha) = gravar_documento_protegido(&preparado)?;
                    if !self.esta_aberto() {
                        let _ = std::fs::remove_file(&preparado.caminho_destino);
                        return Err(ErroSubstituicao::CofreTravado);
                    }
                    let entrega = EntregaDocumento {
                        id: id_curto_hex(),
                        caminho_7z: preparado.caminho_destino.display().to_string(),
                        nome_arquivo: preparado.nome_arquivo,
                        formato: preparado.formato.extensao().to_string(),
                        trocadas: preparado.trocadas,
                        chaves_usadas: preparado.chaves_usadas,
                        criado_em: agora_rfc3339(),
                        senha,
                    };
                    travar(&self.entregas_documentos).push(entrega.clone());
                    let aviso = travar(&self.aviso_entregas).clone();
                    if let Some(cb) = aviso {
                        cb(&entrega);
                    }
                    Ok(resultado)
                } else {
                    let resultado = gravar_documento_em_claro(&preparado)?;
                    if !self.esta_aberto() {
                        let _ = std::fs::remove_file(&preparado.caminho_destino);
                        return Err(ErroSubstituicao::CofreTravado);
                    }
                    Ok(resultado)
                }
            }
        }
    }

    /// AIE-92: cria um rascunho de e-mail com as variáveis do cofre e o abre no Outlook (COM no
    /// clássico; `.eml` com `X-Unsent: 1` no novo). Nunca envia e não salva em Rascunhos. Anexos
    /// relativos partem da pasta do cofre do Obsidian.
    pub fn criar_rascunho_email(
        &self,
        pedido: &PedidoRascunho,
    ) -> Result<ResultadoRascunho, ErroRascunho> {
        self.criar_rascunho_email_com(pedido, |rascunho, pasta| {
            ai_ecosystem_documentos::email::abrir_rascunho(rascunho, pasta)
        })
    }

    /// Como [`Self::criar_rascunho_email`], com a abertura injetada (os testes não abrem o Outlook).
    pub fn criar_rascunho_email_com(
        &self,
        pedido: &PedidoRascunho,
        abrir: impl FnOnce(
            &ai_ecosystem_documentos::email::RascunhoEmail,
            &std::path::Path,
        ) -> Result<
            ai_ecosystem_documentos::email::MetodoAbertura,
            ai_ecosystem_documentos::email::ErroEmail,
        >,
    ) -> Result<ResultadoRascunho, ErroRascunho> {
        if !self.esta_aberto() {
            return Err(ErroRascunho::CofreTravado);
        }
        let resolvido = PedidoRascunho {
            para: pedido.para.clone(),
            cc: pedido.cc.clone(),
            cco: pedido.cco.clone(),
            assunto: pedido.assunto.clone(),
            corpo: pedido.corpo.clone(),
            formato: pedido.formato,
            anexos: pedido
                .anexos
                .iter()
                .map(|a| self.resolver_caminho_pedido(a))
                .collect(),
            dry_run: pedido.dry_run,
        };
        let agrupamentos = self.copiar_agrupamentos();
        let preparado = preparar_rascunho(&resolvido, &agrupamentos)?;
        if pedido.dry_run {
            return Ok(resultado_rascunho(None, &preparado, true));
        }
        if !self.esta_aberto() {
            return Err(ErroRascunho::CofreTravado);
        }
        let pasta = self
            .pasta_dados
            .join(ai_ecosystem_documentos::email::PASTA_RASCUNHOS);
        let metodo = abrir(&preparado.rascunho, &pasta)?;
        Ok(resultado_rascunho(Some(metodo), &preparado, false))
    }

    /// Lista as entregas de documentos atualmente na fila em memória (vazia quando o cofre está travado).
    pub fn listar_entregas_documentos(&self) -> Vec<EntregaDocumento> {
        if !self.esta_aberto() {
            return Vec::new();
        }
        travar(&self.entregas_documentos).clone()
    }

    /// Zera a senha e remove da fila em memória a entrega identificada por `id`.
    pub fn descartar_entrega_documento(&self, id: &str) -> bool {
        let mut guarda = travar(&self.entregas_documentos);
        let Some(pos) = guarda.iter().position(|e| e.id == id) else {
            return false;
        };
        let mut removida = guarda.remove(pos);
        removida.senha.zeroize();
        true
    }

    async fn executar_api_interna(
        &self,
        tool_id: &str,
        args: Value,
        _modulo_chamador: &str,
    ) -> Value {
        if !self.esta_aberto() {
            return erro_cofre_travado();
        }
        let (segredos, valores) = self.copiar_registros();
        let (resposta, usados) =
            executar_tool_api(&self.catalogo(), tool_id, args, segredos, valores).await;
        self.marcar_uso_em_segundo_plano(usados).await;
        resposta
    }

    fn copiar_registros(&self) -> (Vec<Segredo>, Vec<Valor>) {
        let guarda = ler(&self.cofre);
        (guarda.segredos().to_vec(), guarda.valores().to_vec())
    }

    fn copiar_agrupamentos(&self) -> Vec<Agrupamento> {
        let guarda = ler(&self.cofre);
        guarda.agrupamentos().to_vec()
    }

    fn atualizar_redatores(&self) {
        let (padrao, inspector) = {
            let guarda = ler(&self.cofre);
            (
                Redator::de_cofre_completo(
                    guarda.segredos(),
                    guarda.valores(),
                    guarda.agrupamentos(),
                    MASCARA_PADRAO,
                ),
                Redator::de_cofre_completo(
                    guarda.segredos(),
                    guarda.valores(),
                    guarda.agrupamentos(),
                    MASCARA_INSPECTOR,
                ),
            )
        };
        *escrever(&self.redator_atual) = padrao;
        *escrever(&self.redator_inspector) = inspector;
        // O resumo do catálogo depende do redator (campos de instância ocultos): refaz na próxima leitura.
        *travar(&self.resumo_catalogo) = None;
    }

    async fn marcar_uso_em_segundo_plano(&self, nomes: Vec<String>) {
        if nomes.is_empty() {
            return;
        }
        let cofre = Arc::clone(&self.cofre);
        let _ = tokio::task::spawn_blocking(move || {
            let mut guarda = escrever(&cofre);
            let _ = guarda.marcar_uso(&nomes);
        })
        .await;
    }

    /// Executa `env_criar_secret` com uma espera configurável (parâmetro interno para os testes).
    #[doc(hidden)]
    pub async fn chamar_criar_secret_com_espera(
        &self,
        agente: &str,
        args: Value,
        espera: Duration,
    ) -> Value {
        let sugestao = match validar_pedido_criacao(&args) {
            Ok(s) => s,
            Err(erro_mcp) => return erro_mcp,
        };

        let pedido = PedidoSegredo {
            id: id_curto_hex(),
            nome_sugerido: sugestao.nome_sugerido,
            tipo_sugerido: sugestao.tipo_sugerido,
            dominios_sugeridos: sugestao.dominios_sugeridos,
            descricao: sugestao.descricao,
            agente: agente.to_string(),
            criado_em: agora_rfc3339(),
        };

        match self.pedidos.pedir(pedido, espera).await {
            RespostaPedido::Criar(novo) => {
                let cofre = Arc::clone(&self.cofre);
                let resultado = tokio::task::spawn_blocking(move || {
                    let mut guarda = escrever(&cofre);
                    guarda.adicionar_segredo(novo)
                })
                .await;

                match resultado {
                    Ok(Ok(segredo)) => {
                        self.atualizar_redatores();
                        texto_mcp(&format!("Secret {} criada", segredo.nome))
                    }
                    Ok(Err(e)) => json!({
                        "content": [{ "type": "text", "text": e.to_string() }],
                        "isError": true,
                    }),
                    Err(e) => json!({
                        "content": [{ "type": "text", "text": format!("Erro interno ao gravar segredo: {e}") }],
                        "isError": true,
                    }),
                }
            }
            RespostaPedido::Cancelado => texto_mcp("cancelado"),
            RespostaPedido::Expirado => texto_mcp("expirado"),
        }
    }

    /// Lista resumos seguros de todos os segredos (sem valor nem usuário).
    pub fn resumo_segredos(&self) -> Vec<SegredoResumo> {
        let guarda = ler(&self.cofre);
        guarda.segredos().iter().map(SegredoResumo::from).collect()
    }

    /// Lista resumos seguros de todos os Values (sem o valor).
    pub fn resumo_valores(&self) -> Vec<ValorResumo> {
        let guarda = ler(&self.cofre);
        guarda.valores().iter().map(ValorResumo::from).collect()
    }

    /// Cria um novo segredo no cofre e atualiza o redator.
    pub fn criar_segredo(&self, novo: NovoSegredo) -> ResultadoSegredos<SegredoResumo> {
        let resumo = {
            let mut guarda = escrever(&self.cofre);
            let criado = guarda.adicionar_segredo(novo)?;
            SegredoResumo::from(&criado)
        };
        self.atualizar_redatores();
        Ok(resumo)
    }

    /// Edita um segredo existente no cofre e atualiza o redator quando houver mudança.
    pub fn editar_segredo(
        &self,
        nome: &str,
        alteracao: AlteracaoSegredo,
    ) -> ResultadoSegredos<SegredoResumo> {
        let (resumo, mudou) = {
            let mut guarda = escrever(&self.cofre);
            let antes = guarda.segredo(nome).cloned();
            let atualizado = guarda.atualizar_segredo(nome, alteracao)?;
            let mudou = antes.as_ref() != Some(&atualizado);
            (SegredoResumo::from(&atualizado), mudou)
        };
        if mudou {
            self.atualizar_redatores();
        }
        Ok(resumo)
    }

    /// Remove um segredo pelo nome e atualiza o redator quando removido.
    pub fn remover_segredo(&self, nome: &str) -> ResultadoSegredos<bool> {
        let removeu = {
            let mut guarda = escrever(&self.cofre);
            guarda.remover_segredo(nome)?
        };
        if removeu {
            self.atualizar_redatores();
        }
        Ok(removeu)
    }

    /// Cria um novo Value no cofre e atualiza o redator.
    pub fn criar_valor(&self, novo: NovoValor) -> ResultadoSegredos<ValorResumo> {
        let resumo = {
            let mut guarda = escrever(&self.cofre);
            let criado = guarda.adicionar_valor(novo, None)?;
            ValorResumo::from(&criado)
        };
        self.atualizar_redatores();
        Ok(resumo)
    }

    /// Edita um Value existente no cofre e atualiza o redator.
    pub fn editar_valor(
        &self,
        nome: &str,
        alteracao: AlteracaoValor,
    ) -> ResultadoSegredos<ValorResumo> {
        let resumo = {
            let mut guarda = escrever(&self.cofre);
            let atualizado = guarda.atualizar_valor(nome, alteracao)?;
            ValorResumo::from(&atualizado)
        };
        self.atualizar_redatores();
        Ok(resumo)
    }

    /// Remove um Value pelo nome e atualiza o redator quando removido.
    pub fn remover_valor(&self, nome: &str) -> ResultadoSegredos<bool> {
        let removeu = {
            let mut guarda = escrever(&self.cofre);
            guarda.remover_valor(nome)?
        };
        if removeu {
            self.atualizar_redatores();
        }
        Ok(removeu)
    }

    /// Lista todos os tipos de agrupamento (predefinidos e personalizados).
    pub fn resumo_tipos_agrupamento(&self) -> Vec<DefinicaoTipo> {
        let guarda = ler(&self.cofre);
        guarda.listar_todos_tipos()
    }

    /// Cria um novo tipo personalizado de agrupamento.
    pub fn criar_tipo_agrupamento(
        &self,
        novo: NovoTipoAgrupamento,
    ) -> ResultadoSegredos<DefinicaoTipo> {
        let mut guarda = escrever(&self.cofre);
        guarda.criar_tipo_agrupamento(novo)
    }

    /// Remove um tipo personalizado de agrupamento pelo identificador.
    pub fn remover_tipo_agrupamento(&self, id: &str) -> ResultadoSegredos<bool> {
        let mut guarda = escrever(&self.cofre);
        guarda.remover_tipo_agrupamento(id)
    }

    /// Lista resumos seguros de todos os agrupamentos (sem expor tokens ou dados pessoais).
    pub fn resumo_agrupamentos(&self) -> Vec<AgrupamentoResumo> {
        let guarda = ler(&self.cofre);
        guarda
            .agrupamentos()
            .iter()
            .map(AgrupamentoResumo::from)
            .collect()
    }

    /// Cria um novo agrupamento no cofre e atualiza o redator.
    pub fn criar_agrupamento(&self, novo: NovoAgrupamento) -> ResultadoSegredos<AgrupamentoResumo> {
        let resumo = {
            let mut guarda = escrever(&self.cofre);
            let criado = guarda.criar_agrupamento(novo)?;
            AgrupamentoResumo::from(&criado)
        };
        self.atualizar_redatores();
        Ok(resumo)
    }

    /// Edita um agrupamento existente no cofre e atualiza o redator.
    pub fn editar_agrupamento(
        &self,
        id: &str,
        alteracao: AlteracaoAgrupamento,
    ) -> ResultadoSegredos<AgrupamentoResumo> {
        let resumo = {
            let mut guarda = escrever(&self.cofre);
            let atualizado = guarda.editar_agrupamento(id, alteracao)?;
            AgrupamentoResumo::from(&atualizado)
        };
        self.atualizar_redatores();
        Ok(resumo)
    }

    /// Situação de cada referência `{{Grupo.campo}}` do texto da nota (AIE-70), sem valores.
    pub fn analisar_referencias_nota(
        &self,
        texto: &str,
    ) -> Result<Vec<ReferenciaDaNota>, ErroExportacao> {
        if !self.esta_aberto() {
            return Err(ErroExportacao::CofreTravado);
        }
        Ok(analisar_referencias(texto, &self.copiar_agrupamentos()))
    }

    /// Valores das referências para a prévia visual da nota (AIE-70). Só os tipos escolhidos;
    /// o resultado vai para a tela e nunca para a IA nem para os logs.
    pub fn previa_referencias_nota(
        &self,
        referencias: &[String],
        tipos: &[Sensibilidade],
    ) -> Result<Vec<ItemPrevia>, ErroExportacao> {
        if !self.esta_aberto() {
            return Err(ErroExportacao::CofreTravado);
        }
        Ok(resolver_para_previa(
            referencias,
            &self.copiar_agrupamentos(),
            tipos,
        ))
    }

    /// Gera o PDF da nota em memória para prévia visual (AIE-70). Nunca grava em disco.
    pub fn previa_pdf_nota(
        &self,
        texto: &str,
        tipos: &[Sensibilidade],
    ) -> Result<ResultadoPreviaPdf, ErroExportacao> {
        if !self.esta_aberto() {
            return Err(ErroExportacao::CofreTravado);
        }
        gerar_previa_pdf(texto, &self.copiar_agrupamentos(), tipos)
    }

    /// Exporta a nota com os valores no lugar das referências (AIE-70).
    pub fn exportar_nota(
        &self,
        pedido: &PedidoExportacao,
    ) -> Result<ResultadoExportacao, ErroExportacao> {
        if !self.esta_aberto() {
            return Err(ErroExportacao::CofreTravado);
        }
        exportar_nota(pedido, &self.copiar_agrupamentos())
    }

    /// Remove um agrupamento pelo identificador e atualiza o redator quando removido.
    pub fn remover_agrupamento(&self, id: &str) -> ResultadoSegredos<bool> {
        let removeu = {
            let mut guarda = escrever(&self.cofre);
            guarda.remover_agrupamento(id)?
        };
        if removeu {
            self.atualizar_redatores();
        }
        Ok(removeu)
    }

    /// Importa segredos e Values do `vault.enc` do plugin usando a senha do plugin.
    pub fn importar_do_plugin(&self, senha: &str) -> ResultadoSegredos<RelatorioImportacao> {
        let relatorio = {
            let mut guarda = escrever(&self.cofre);
            importar_do_plugin(&self.pasta_cofre, senha, &mut guarda)?
        };
        if relatorio.segredos_importados > 0 || relatorio.valores_importados > 0 {
            self.atualizar_redatores();
        }
        Ok(relatorio)
    }

    /// Gera um novo código de recuperação e substitui o anterior no arquivo do cofre.
    pub fn novo_codigo(&self) -> ResultadoSegredos<Zeroizing<String>> {
        let codigo = {
            let mut guarda = escrever(&self.cofre);
            guarda.novo_codigo()?
        };
        // Qualquer código inicial ainda pendente foi invalidado pelo novo.
        *travar(&self.codigo_pendente) = None;
        Ok(codigo)
    }

    /// Recifra o cofre com uma nova chave derivada da senha do app.
    pub fn recifrar_para(&self, chave: &Chave) -> ResultadoSegredos<()> {
        let mut guarda = escrever(&self.cofre);
        guarda.recifrar_para(chave)
    }

    /// Usa o valor de um segredo dentro do processo do app (AIE-61: variável de ambiente de um
    /// processo filho, como o token do Claude Code). O valor só existe dentro de `f`: quem chama
    /// não pode mandá-lo para tela, log ou arquivo. `None` quando o segredo não existe.
    pub fn com_valor_segredo<T>(&self, nome: &str, f: impl FnOnce(&str) -> T) -> Option<T> {
        let guarda = ler(&self.cofre);
        guarda.segredo(nome).map(|s| f(s.valor.expor()))
    }

    /// Estado atual do módulo para exibição na interface.
    pub fn estado_segredos(&self) -> EstadoSegredos {
        let (segredos, valores, agrupamentos) = {
            let guarda = ler(&self.cofre);
            (
                guarda.segredos().len(),
                guarda.valores().len(),
                guarda.agrupamentos().len(),
            )
        };
        let catalogo = self.catalogo();
        let instancias = catalogo
            .instancias_por_tag
            .values()
            .flat_map(|lista| lista.iter().map(|i| i.caminho.as_str()))
            .collect::<HashSet<&str>>()
            .len();

        EstadoSegredos {
            aberto: true,
            erro: None,
            segredos,
            valores,
            agrupamentos,
            pacotes: ler(&self.pacotes).len(),
            tools_api: catalogo.tools.len(),
            instancias,
            plugin_tem_cofre: plugin_tem_cofre(&self.pasta_cofre),
            codigo_pendente: travar(&self.codigo_pendente).is_some(),
        }
    }
}

/// Pacote de API (`.db`) carregado do cofre.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PacoteApiResumo {
    pub id: String,
    pub nome: String,
    pub versao: String,
    pub app: String,
    pub tag: String,
    pub service_tag: Option<String>,
    pub service_param: Option<String>,
    pub pasta: Option<String>,
    pub arquivo: String,
    pub total_tools: usize,
}

/// Campo de uma instância mostrado na interface; o valor nunca expõe segredo.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CampoInstanciaResumo {
    pub nome: String,
    pub valor: String,
    pub oculto: bool,
}

/// Instância (nota de cliente/serviço) do catálogo, sem valores sensíveis.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct InstanciaResumo {
    pub id: String,
    pub nome: String,
    pub caminho: String,
    pub tags: Vec<String>,
    pub campos: Vec<CampoInstanciaResumo>,
}

/// Tool de API do catálogo, para consulta na interface.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ToolApiResumo {
    pub id: String,
    pub titulo: String,
    pub descricao: String,
    pub categoria: String,
    pub efeito: String,
    pub grava: bool,
    pub request_id: Option<String>,
    pub metodo: Option<String>,
    pub path: Option<String>,
    pub service_tag: Option<String>,
    pub service_param: Option<String>,
    pub parametros: Vec<String>,
    pub obrigatorios: Vec<String>,
}

/// Request cadastrada nos pacotes.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct RequestApiResumo {
    pub id: String,
    pub titulo: String,
    pub metodo: String,
    pub path: String,
    pub categoria: Option<String>,
    pub grava: bool,
    pub descricao: String,
    pub tools_vinculadas: Vec<String>,
}

/// Visão completa do catálogo de API para a tela.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CatalogoApiResumo {
    pub pacotes: Vec<PacoteApiResumo>,
    pub instancias: Vec<InstanciaResumo>,
    pub tools: Vec<ToolApiResumo>,
    pub requests: Vec<RequestApiResumo>,
    pub avisos: Vec<String>,
}

const MAX_VALOR_CAMPO: usize = 200;

fn nome_campo_sensivel(nome: &str) -> bool {
    let n = nome.to_lowercase();
    [
        "token",
        "senha",
        "password",
        "secret",
        "segredo",
        "key",
        "chave",
        "auth",
        "credencial",
        "bearer",
        "basic",
        "pat",
        "cookie",
        "private",
    ]
    .iter()
    .any(|p| n.contains(p))
}

/// Mostra só o que é seguro: placeholders `{{...}}` aparecem como escritos (são referências);
/// valores literais de campos sensíveis ou que batem com algum segredo do cofre ficam ocultos.
fn campo_instancia_resumo(
    nome: &str,
    valor: &Value,
    redator: Option<&Redator>,
) -> CampoInstanciaResumo {
    let texto = match valor {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        outro => outro.to_string(),
    };
    let eh_placeholder = texto.contains("{{") && texto.contains("}}");
    let bateu_redator = redator.is_some_and(|r| r.redigir(&texto).1 > 0);
    if !texto.is_empty() && (bateu_redator || (nome_campo_sensivel(nome) && !eh_placeholder)) {
        return CampoInstanciaResumo {
            nome: nome.to_string(),
            valor: String::new(),
            oculto: true,
        };
    }
    let valor: String = texto.chars().take(MAX_VALOR_CAMPO).collect();
    CampoInstanciaResumo {
        nome: nome.to_string(),
        valor,
        oculto: false,
    }
}

fn extrair_tags_frontmatter_instancia(campos: &serde_json::Map<String, Value>) -> Vec<String> {
    let mut saida = Vec::new();
    for chave in ["tags", "tag"] {
        let Some(val) = campos.get(chave) else {
            continue;
        };
        match val {
            Value::Array(itens) => {
                for item in itens {
                    if let Some(s) = item.as_str() {
                        let limpo = s.trim().trim_start_matches('#').to_string();
                        if !limpo.is_empty() {
                            saida.push(limpo);
                        }
                    }
                }
            }
            Value::String(s) => {
                for parte in s.split(|c: char| c.is_whitespace() || c == ',') {
                    let limpo = parte.trim().trim_start_matches('#').to_string();
                    if !limpo.is_empty() {
                        saida.push(limpo);
                    }
                }
            }
            _ => {}
        }
    }
    saida
}

fn montar_resumo_catalogo_api(
    pasta_cofre: &std::path::Path,
    pacotes: &[crate::pacotes::Pacote],
    catalogo: &CatalogoApi,
    redator: Option<&Redator>,
) -> CatalogoApiResumo {
    let pacotes_resumo = pacotes
        .iter()
        .map(|p| {
            let arquivo = p
                .caminho_db
                .strip_prefix(pasta_cofre)
                .unwrap_or(&p.caminho_db)
                .to_string_lossy()
                .replace('\\', "/");
            PacoteApiResumo {
                id: p.id.clone(),
                nome: if p.nome.trim().is_empty() {
                    p.pasta.clone().unwrap_or_else(|| arquivo.clone())
                } else {
                    p.nome.clone()
                },
                versao: p.versao.clone(),
                app: p.app.clone(),
                tag: p.tag.clone(),
                service_tag: p.service_tag.clone(),
                service_param: p.service_param.clone(),
                pasta: p.pasta.clone(),
                arquivo,
                total_tools: p.tool_ids.len(),
            }
        })
        .collect();

    let mut tags_por_caminho: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (tag, lista) in &catalogo.instancias_por_tag {
        for i in lista {
            let conjunto = tags_por_caminho.entry(i.caminho.clone()).or_default();
            let limpo = tag.trim().trim_start_matches('#').to_string();
            if !limpo.is_empty() {
                conjunto.insert(limpo);
            }
            for extra in extrair_tags_frontmatter_instancia(&i.campos) {
                conjunto.insert(extra);
            }
        }
    }

    let mut vistos = HashSet::new();
    let mut instancias = Vec::new();
    for lista in catalogo.instancias_por_tag.values() {
        for i in lista {
            if !vistos.insert(i.caminho.clone()) {
                continue;
            }
            let tags = tags_por_caminho
                .remove(&i.caminho)
                .map(|s| s.into_iter().collect())
                .unwrap_or_default();
            let mut campos: Vec<CampoInstanciaResumo> = i
                .campos
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "tags" | "tag"))
                .map(|(k, v)| campo_instancia_resumo(k, v, redator))
                .collect();
            campos.sort_by_key(|a| a.nome.to_lowercase());
            instancias.push(InstanciaResumo {
                id: i.id.clone(),
                nome: i.nome_nota.clone(),
                caminho: i.caminho.clone(),
                tags,
                campos,
            });
        }
    }
    instancias.sort_by(|a, b| {
        a.nome
            .to_lowercase()
            .cmp(&b.nome.to_lowercase())
            .then_with(|| a.caminho.cmp(&b.caminho))
    });

    let mut tools_por_request: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for t in catalogo.tools.values() {
        if let Some(req_id) = &t.request_id {
            tools_por_request
                .entry(req_id.clone())
                .or_default()
                .push(t.id.clone());
        }
    }

    let tools = catalogo
        .tools
        .values()
        .map(|t| {
            let req = t
                .request_id
                .as_deref()
                .and_then(|id| catalogo.requisicoes.get(id));
            let obrigatorios: Vec<String> = t
                .schema
                .get("required")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .filter(|&nome| nome != "max_chars")
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let mut parametros: Vec<String> = t
                .schema
                .get("properties")
                .and_then(Value::as_object)
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default();
            parametros.sort_by(|a, b| {
                let a_req = obrigatorios.contains(a);
                let b_req = obrigatorios.contains(b);
                b_req.cmp(&a_req).then_with(|| a.cmp(b))
            });
            let descricao_bruta: String = t.descricao.chars().take(MAX_VALOR_CAMPO * 2).collect();
            let descricao = match redator {
                Some(r) => r.redigir(&descricao_bruta).0,
                None => descricao_bruta,
            };
            ToolApiResumo {
                id: t.id.clone(),
                titulo: t.titulo.clone(),
                descricao,
                categoria: t.categoria.clone(),
                efeito: t.efeito.clone(),
                grava: t.grava,
                request_id: t.request_id.clone(),
                metodo: req.map(|r| r.metodo.clone()).filter(|m| !m.is_empty()),
                path: req.map(|r| r.path.clone()).filter(|p| !p.is_empty()),
                service_tag: t.service_tag.clone(),
                service_param: t.service_param.clone(),
                parametros,
                obrigatorios,
            }
        })
        .collect();

    let requests = catalogo
        .requisicoes
        .values()
        .map(|r| {
            let descricao_bruta: String = r.descricao.chars().take(MAX_VALOR_CAMPO * 2).collect();
            let descricao = match redator {
                Some(red) => red.redigir(&descricao_bruta).0,
                None => descricao_bruta,
            };
            RequestApiResumo {
                id: r.id.clone(),
                titulo: r.titulo.clone(),
                metodo: r.metodo.clone(),
                path: r.path.clone(),
                categoria: r.categoria.clone(),
                grava: r.grava,
                descricao,
                tools_vinculadas: tools_por_request.remove(&r.id).unwrap_or_default(),
            }
        })
        .collect();

    CatalogoApiResumo {
        pacotes: pacotes_resumo,
        instancias,
        tools,
        requests,
        avisos: catalogo.avisos.clone(),
    }
}

impl ServicoSegredos {
    /// Pacotes, instâncias, tools e requests carregados do cofre, sem valores de segredo.
    pub fn resumo_catalogo_api(&self) -> CatalogoApiResumo {
        let catalogo = self.catalogo();
        let pacotes = Arc::clone(&*ler(&self.pacotes));
        let guarda_redator = ler(&self.redator_inspector);
        montar_resumo_catalogo_api(
            &self.pasta_cofre,
            &pacotes,
            &catalogo,
            Some(&guarda_redator),
        )
    }

    /// Catálogo de API carregado (pode ser trocado por `recarregar_catalogo_api`).
    fn catalogo(&self) -> Arc<CatalogoApi> {
        Arc::clone(&*ler(&self.catalogo))
    }

    /// Resumo do catálogo serializado em JSON, guardado em cache até o cofre de segredos ou o
    /// catálogo mudar. A primeira chamada monta o resumo; as seguintes só devolvem o cache.
    pub fn resumo_catalogo_api_json(&self) -> Arc<String> {
        if let Some(pronto) = travar(&self.resumo_catalogo).as_ref() {
            return Arc::clone(pronto);
        }
        let json = Arc::new(serde_json::to_string(&self.resumo_catalogo_api()).unwrap_or_default());
        *travar(&self.resumo_catalogo) = Some(Arc::clone(&json));
        json
    }

    /// Indica que um arquivo do cofre mudou desde a última carga do catálogo.
    pub fn marcar_catalogo_desatualizado(&self) {
        self.catalogo_desatualizado.store(true, Ordering::SeqCst);
    }

    /// `true` quando algum `.db` ou nota mudou desde a última carga do catálogo.
    pub fn catalogo_desatualizado(&self) -> bool {
        self.catalogo_desatualizado.load(Ordering::SeqCst)
    }

    /// Relê pacotes `.db` e notas de instância do disco, troca o catálogo em uso e refaz o cache
    /// do resumo. Feito em segundo plano pela tela; quem já está usando o catálogo antigo termina
    /// com ele.
    pub fn recarregar_catalogo_api(&self) -> Arc<String> {
        self.catalogo_desatualizado.store(false, Ordering::SeqCst);
        let (catalogo, pacotes) = CatalogoApi::carregar_com_pacotes(&self.pasta_cofre);
        *escrever(&self.catalogo) = Arc::new(catalogo);
        *escrever(&self.pacotes) = Arc::new(pacotes);
        *travar(&self.resumo_catalogo) = None;
        self.resumo_catalogo_api_json()
    }
}

struct AprovadorJanela<'a> {
    aprovacoes: Option<&'a Arc<Aprovacoes>>,
    espera: Duration,
    ctx: &'a ContextoChamadaNativa,
}

impl Aprovador for AprovadorJanela<'_> {
    fn pedir<'a>(&'a self, resumo: String) -> Futuro<'a, bool> {
        Box::pin(async move {
            let Some(aprovacoes) = self.aprovacoes else {
                return false;
            };
            let pedido = PedidoAprovacao {
                id: id_curto_hex(),
                tool: "http_request".to_string(),
                agente: self.ctx.agente.clone(),
                sessao: self.ctx.sessao.clone(),
                projeto: self.ctx.projeto.clone(),
                resumo_args: resumo,
                criado_em: agora_rfc3339(),
            };
            matches!(
                aprovacoes.pedir(pedido, self.espera).await,
                DecisaoAprovacao::Aprovado
            )
        })
    }
}

impl ModuloNativo for ServicoSegredos {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        let mut todas = definicoes_nativas();
        todas.extend(self.catalogo().para_catalogo());
        todas
    }

    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value> {
        Box::pin(async move {
            let ctx = ContextoChamadaNativa::default();
            self.chamar_com_contexto(&ctx, tool, args).await
        })
    }

    fn chamar_com_contexto<'a>(
        &'a self,
        ctx: &'a ContextoChamadaNativa,
        tool: &'a str,
        args: Value,
    ) -> Futuro<'a, Value> {
        Box::pin(async move {
            match tool {
                "list_secrets" => {
                    let (segredos, valores) = self.copiar_registros();
                    chamar_listar_segredos(&segredos, &valores, &args)
                }
                "list_groups" => {
                    if !self.esta_aberto() {
                        return erro_cofre_travado_agrupamentos();
                    }
                    let agrupamentos = self.copiar_agrupamentos();
                    chamar_listar_agrupamentos(&agrupamentos, &args)
                }
                "fill_document" => {
                    if !self.esta_aberto() {
                        return erro_cofre_travado_documentos();
                    }
                    let mut pedido = match validar_pedido_preenchimento(&args) {
                        Ok(p) => p,
                        Err(erro_mcp) => return erro_mcp,
                    };
                    // Invariante MCP: saída via MCP é sempre protegida em .7z com senha aleatória.
                    pedido.proteger = true;
                    let Some(servico) = self.auto_ref.upgrade() else {
                        return erro_cofre_travado_documentos();
                    };
                    let resultado =
                        tokio::task::spawn_blocking(move || servico.preencher_documento(&pedido))
                            .await;
                    match resultado {
                        Ok(res) => resultado_preenchimento_mcp(res),
                        Err(e) => resultado_preenchimento_mcp(Err(ErroSubstituicao::Gravacao(
                            format!("Erro interno ao preencher documento: {e}"),
                        ))),
                    }
                }
                "create_email_draft" => {
                    if !self.esta_aberto() {
                        return resultado_rascunho_mcp(Err(ErroRascunho::CofreTravado));
                    }
                    let pedido = match validar_pedido_rascunho(&args) {
                        Ok(p) => p,
                        Err(erro_mcp) => return erro_mcp,
                    };
                    let Some(servico) = self.auto_ref.upgrade() else {
                        return resultado_rascunho_mcp(Err(ErroRascunho::CofreTravado));
                    };
                    let resultado =
                        tokio::task::spawn_blocking(move || servico.criar_rascunho_email(&pedido))
                            .await;
                    match resultado {
                        Ok(res) => resultado_rascunho_mcp(res),
                        Err(e) => resultado_rascunho_mcp(Err(ErroRascunho::Email(
                            ai_ecosystem_documentos::email::ErroEmail::Abertura(format!(
                                "erro interno: {e}"
                            )),
                        ))),
                    }
                }
                "http_request" => {
                    let (segredos, valores) = self.copiar_registros();
                    let aprovador = AprovadorJanela {
                        aprovacoes: self.aprovacoes.as_ref(),
                        espera: self.espera_aprovacao,
                        ctx,
                    };
                    let catalogo = self.catalogo();
                    let (resposta, usados) = executar_http_request(
                        args,
                        segredos,
                        valores,
                        &aprovador,
                        &self.pasta_dados,
                        Some(&catalogo),
                        Some(&self.vistas),
                        &ctx.agente,
                    )
                    .await;
                    self.marcar_uso_em_segundo_plano(usados).await;
                    resposta
                }
                "get_tool_authoring_guide" => chamar_guia(&args),
                "env_criar_secret" => {
                    self.chamar_criar_secret_com_espera(&ctx.agente, args, ESPERA_PEDIDO_SEGREDO)
                        .await
                }
                outro if self.catalogo().tools.contains_key(outro) => {
                    self.executar_api_interna(outro, args, MODULO).await
                }
                desconhecida => json!({
                    "content": [{ "type": "text", "text": format!("Tool desconhecida: {desconhecida}") }],
                    "isError": true,
                }),
            }
        })
    }

    fn estado(&self) -> Value {
        serde_json::to_value(self.estado_segredos()).unwrap_or(Value::Null)
    }

    fn tools_assumidas(&self) -> bool {
        true
    }

    fn redator(&self) -> Option<RedatorCore> {
        let redator = Arc::clone(&self.redator_atual);
        Some(Arc::new(move |texto: &str| {
            let guarda = ler(&redator);
            guarda.redigir(texto).0
        }))
    }

    fn cofre_segredos(&self) -> Option<Arc<dyn CofreSegredos>> {
        self.auto_ref
            .upgrade()
            .map(|servico| Arc::new(AdaptadorCofre { servico }) as Arc<dyn CofreSegredos>)
    }

    fn executor_tools(&self) -> Option<Arc<dyn ExecutorTools>> {
        self.auto_ref.upgrade().map(|servico| {
            Arc::new(AdaptadorExecutor {
                servico: Arc::downgrade(&servico),
            }) as Arc<dyn ExecutorTools>
        })
    }

    fn trocar_chave(&self, nova: &Chave) -> Resultado<()> {
        self.recifrar_para(nova)
            .map_err(|e| ErroNucleo::Modulo(e.to_string()))
    }

    fn codigo_pendente(&self) -> bool {
        travar(&self.codigo_pendente).is_some()
    }
}

/// Adaptador que expõe o [`ServicoSegredos`] como [`ExecutorTools`] para outros módulos nativos
/// chamarem tools de API do catálogo pelo mesmo caminho seguro do cofre.
pub struct AdaptadorExecutor {
    servico: Weak<ServicoSegredos>,
}

impl ExecutorTools for AdaptadorExecutor {
    fn executar<'a>(
        &'a self,
        tool_id: &'a str,
        args: Value,
        modulo_chamador: &'a str,
    ) -> Futuro<'a, Value> {
        Box::pin(async move {
            let Some(servico) = self.servico.upgrade() else {
                return erro_cofre_travado();
            };
            servico
                .executar_api_interna(tool_id, args, modulo_chamador)
                .await
        })
    }
}

/// Adaptador que expõe o [`ServicoSegredos`] como [`CofreSegredos`] para o núcleo e outros
/// módulos nativos.
pub struct AdaptadorCofre {
    servico: Arc<ServicoSegredos>,
}

impl CofreSegredos for AdaptadorCofre {
    fn esta_travado(&self) -> bool {
        !self.servico.esta_aberto()
    }

    fn requisicao<'a>(
        &'a self,
        pedido: PedidoHttpInterno,
        modulo_chamador: &'a str,
    ) -> Futuro<'a, Result<RespostaHttpInterna, String>> {
        Box::pin(async move {
            let (segredos, valores) = self.servico.copiar_registros();
            let (resposta, usados) =
                executar_interno_com_uso(pedido, segredos, valores, modulo_chamador).await;
            self.servico.marcar_uso_em_segundo_plano(usados).await;
            resposta
        })
    }

    fn redigir(&self, texto: &str) -> String {
        if texto.is_empty() {
            return String::new();
        }
        ler(&self.servico.redator_inspector).redigir(texto).0
    }

    fn listar_metadados(&self) -> Vec<MetadadosSegredo> {
        let guarda = ler(&self.servico.cofre);
        let mut lista: Vec<MetadadosSegredo> = guarda
            .segredos()
            .iter()
            .map(|s| MetadadosSegredo {
                nome: s.nome.clone(),
                tipo: tipo_segredo_texto(s.tipo).to_string(),
                hosts: s.hosts_permitidos.clone(),
                descricao: s.descricao.clone(),
            })
            .collect();
        lista.sort_by(|a, b| a.nome.cmp(&b.nome));
        lista
    }

    fn resolver_valores(
        &self,
        nomes: &[String],
    ) -> Result<BTreeMap<String, Zeroizing<String>>, String> {
        let mut resultado = BTreeMap::new();
        {
            let guarda = ler(&self.servico.cofre);
            for nome in nomes {
                let valor = guarda
                    .valor(nome)
                    .ok_or_else(|| format!("Value não encontrado: {nome}"))?;
                resultado.insert(
                    nome.clone(),
                    Zeroizing::new(valor.valor.expor().to_string()),
                );
            }
        }
        if !nomes.is_empty() {
            let mut guarda = escrever(&self.servico.cofre);
            let _ = guarda.marcar_uso(nomes);
        }
        Ok(resultado)
    }

    fn ambiente_com_segredos(
        &self,
        mapa: &BTreeMap<String, String>,
        _modulo_chamador: &str,
    ) -> Result<BTreeMap<String, Zeroizing<String>>, String> {
        let mut resolvido = BTreeMap::new();
        let mut usados = Vec::new();

        {
            let guarda = ler(&self.servico.cofre);
            for (chave, bruto) in mapa {
                let achados = encontrar(bruto);
                if tem_texto_tipo_placeholder(bruto) && contar_tentativas(bruto) != achados.len() {
                    return Err(format!(
                        "Placeholder malformado na variável de ambiente \"{chave}\"."
                    ));
                }

                let mut saida = String::with_capacity(bruto.len());
                let mut cursor = 0;
                for p in &achados {
                    if !matches!(p.tipo, TipoPlaceholder::Secret | TipoPlaceholder::Value) {
                        return Err(format!(
                            "Somente placeholders {{{{secret:NOME}}}} ou {{{{value:NOME}}}} são aceitos na variável de ambiente \"{chave}\"."
                        ));
                    }
                    saida.push_str(&bruto[cursor..p.inicio]);
                    let valor_resolvido = if let Some(s) = guarda.segredo(&p.nome) {
                        resolver(p, s).map_err(|e| e.mensagem)?
                    } else if let Some(v) = guarda.valor(&p.nome) {
                        resolver_valor(p, v).map_err(|e| e.mensagem)?
                    } else {
                        return Err(format!("Variável de ambiente desconhecida: {}", p.nome));
                    };
                    saida.push_str(&valor_resolvido);
                    if !usados.iter().any(|n| n == &p.nome) {
                        usados.push(p.nome.clone());
                    }
                    cursor = p.fim;
                }
                saida.push_str(&bruto[cursor..]);
                resolvido.insert(chave.clone(), Zeroizing::new(saida));
            }
        }

        if !usados.is_empty() {
            let mut guarda = escrever(&self.servico.cofre);
            guarda.marcar_uso(&usados).map_err(|e| e.to_string())?;
        }
        Ok(resolvido)
    }

    fn adotar_segredo(
        &self,
        dono: &str,
        campo: &str,
        nome_sugerido: &str,
        hosts: Vec<String>,
        valor: Zeroizing<String>,
    ) -> Result<String, String> {
        let aparado = valor.trim();
        if aparado.is_empty() {
            return Err("O valor do segredo é obrigatório para adoção.".to_string());
        }

        let existentes = encontrar(aparado);
        if existentes.len() == 1 && existentes[0].inicio == 0 && existentes[0].fim == aparado.len()
        {
            return Ok(aparado.to_string());
        }

        let nome_base = sanitizar_nome_adotado(nome_sugerido);
        let mut hosts_validos = Vec::new();
        for bruto in hosts {
            let h = bruto.trim();
            if !h.is_empty() && validar_padrao(h).is_ok() && !hosts_validos.iter().any(|x| x == h) {
                hosts_validos.push(h.to_string());
            }
        }
        let qualquer_host = hosts_validos.is_empty();
        let dono_limpo = if dono.trim().is_empty() {
            "app"
        } else {
            dono.trim()
        };

        let nome_final = {
            let mut guarda = escrever(&self.servico.cofre);
            if let Some(existente) = guarda.segredo(&nome_base) {
                if existente.valor.expor() == aparado {
                    return Ok(format!("{{{{secret:{}}}}}", existente.nome));
                }
            }

            let mut candidato = nome_base.clone();
            let mut sufixo = 2usize;
            while guarda.nome_existe(&candidato) {
                if let Some(existente) = guarda.segredo(&candidato) {
                    if existente.valor.expor() == aparado {
                        return Ok(format!("{{{{secret:{}}}}}", existente.nome));
                    }
                }
                candidato = format!("{nome_base}_{sufixo}");
                sufixo += 1;
            }

            let criado = guarda
                .adicionar_segredo(NovoSegredo {
                    nome: candidato.clone(),
                    tipo: TipoSegredo::Token,
                    usuario: None,
                    valor: ValorSecreto::novo(aparado),
                    descricao: format!("Adotado de {dono_limpo} ({campo})"),
                    hosts_permitidos: hosts_validos,
                    qualquer_host,
                    acesso_total: false,
                    http_localhost: false,
                    posicao_url: true,
                    posicao_corpo: false,
                    aprovacao: Aprovacao::Never,
                })
                .map_err(|e| e.to_string())?;
            criado.nome
        };

        self.servico.atualizar_redatores();
        Ok(format!("{{{{secret:{nome_final}}}}}"))
    }
}

/// Fábrica que cria ou abre o cofre de segredos ao destravar o app e conecta à [`AlcaSegredos`].
pub struct FabricaSegredos {
    pub alca: Arc<AlcaSegredos>,
}

impl FabricaModulo for FabricaSegredos {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn requer_chave(&self) -> bool {
        true
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        let Some(chave) = ctx.chave.as_ref() else {
            return Err(ErroNucleo::Modulo(
                "o cofre de segredos precisa da chave do app".to_string(),
            ));
        };

        let cofre = if !CofreArquivo::existe(&ctx.pasta_dados) {
            let (cofre, codigo) = CofreArquivo::criar(&ctx.pasta_dados, chave)
                .map_err(|e| ErroNucleo::Modulo(e.to_string()))?;
            *travar(&self.alca.codigo_pendente) = Some(codigo);
            cofre
        } else {
            let cofre = CofreArquivo::abrir(&ctx.pasta_dados, chave)
                .map_err(|e| ErroNucleo::Modulo(e.to_string()))?;
            *travar(&self.alca.codigo_pendente) = None;
            cofre
        };

        let (catalogo, pacotes) = CatalogoApi::carregar_com_pacotes(&ctx.pasta_cofre);
        let redator_atual = Redator::de_cofre_completo(
            cofre.segredos(),
            cofre.valores(),
            cofre.agrupamentos(),
            MASCARA_PADRAO,
        );
        let redator_inspector = Redator::de_cofre_completo(
            cofre.segredos(),
            cofre.valores(),
            cofre.agrupamentos(),
            MASCARA_INSPECTOR,
        );

        let cofre = Arc::new(RwLock::new(cofre));
        let catalogo = RwLock::new(Arc::new(catalogo));
        let pacotes = RwLock::new(Arc::new(pacotes));
        let pedidos = Arc::clone(&self.alca.pedidos);
        let codigo_pendente = Arc::clone(&self.alca.codigo_pendente);
        let aviso_entregas = Arc::clone(&self.alca.aviso_entregas);

        let servico = Arc::new_cyclic(|auto_ref| ServicoSegredos {
            cofre,
            catalogo,
            pacotes,
            resumo_catalogo: Mutex::new(None),
            catalogo_desatualizado: AtomicBool::new(false),
            pasta_cofre: ctx.pasta_cofre.clone(),
            pasta_dados: ctx.pasta_dados.clone(),
            aprovacoes: ctx.aprovacoes.clone(),
            espera_aprovacao: ctx.espera_aprovacao,
            pedidos,
            codigo_pendente,
            entregas_documentos: Mutex::new(Vec::new()),
            aviso_entregas,
            vistas: Mutex::new(BTreeMap::new()),
            redator_atual: Arc::new(RwLock::new(redator_atual)),
            redator_inspector: RwLock::new(redator_inspector),
            aberto: AtomicBool::new(true),
            auto_ref: auto_ref.clone(),
        });

        *escrever(&self.alca.servico) = Some(Arc::clone(&servico));
        Ok(servico)
    }

    fn fechar(&self) {
        self.alca.limpar();
    }
}

#[cfg(test)]
mod testes_resumo_catalogo {
    use super::*;
    use crate::catalogo_api::ToolApi;
    use crate::instancias::Instancia;
    use crate::pacotes::{Pacote, RequisicaoDb};

    #[test]
    fn campo_sensivel_literal_fica_oculto() {
        let c = campo_instancia_resumo("api_token", &json!("valor-ficticio-123"), None);
        assert!(c.oculto);
        assert!(c.valor.is_empty());
    }

    #[test]
    fn placeholder_e_campo_comum_aparecem() {
        let c = campo_instancia_resumo("api_token", &json!("{{secret:FICTICIO}}"), None);
        assert!(!c.oculto);
        assert_eq!(c.valor, "{{secret:FICTICIO}}");
        let u = campo_instancia_resumo("url", &json!("https://exemplo.invalid"), None);
        assert!(!u.oculto);
    }

    #[test]
    fn valor_que_bate_com_redator_fica_oculto_mesmo_em_campo_comum() {
        let redator = Redator::novo(
            vec![(
                Zeroizing::new("segredo-ficticio-nao-exibir".to_string()),
                None,
            )],
            MASCARA_INSPECTOR,
        );
        let c = campo_instancia_resumo(
            "observacao",
            &json!("contem segredo-ficticio-nao-exibir aqui"),
            Some(&redator),
        );
        assert!(c.oculto);
        assert!(c.valor.is_empty());
    }

    #[test]
    fn resumo_catalogo_api_monta_pacotes_instancias_tools_e_requests_sem_vazar_segredo() {
        let pasta_cofre = PathBuf::from("/cofre");
        let pacotes = vec![Pacote {
            id: "jira".to_string(),
            nome: "Jira Cloud".to_string(),
            versao: "1.0.0".to_string(),
            app: "Jira".to_string(),
            tag: "mcp/jira".to_string(),
            service_tag: Some("atlassian/instance".to_string()),
            service_param: Some("instance".to_string()),
            caminho_db: PathBuf::from("/cofre/MCP/Jira Cloud/tools.db"),
            pasta: Some("Jira Cloud".to_string()),
            tool_ids: vec!["jira_get_issue".to_string()],
        }];

        let mut campos = serde_json::Map::new();
        campos.insert("url".to_string(), json!("https://acme.atlassian.net"));
        campos.insert(
            "auth_token".to_string(),
            json!("token-literal-ficticio-999"),
        );
        campos.insert("credencial".to_string(), json!("{{basic:ACME_BASIC}}"));
        campos.insert("tags".to_string(), json!(["#atlassian/instance/prod"]));

        let mut instancias_por_tag = BTreeMap::new();
        instancias_por_tag.insert(
            "atlassian/instance".to_string(),
            vec![Instancia {
                id: "Acme".to_string(),
                nome_nota: "Jira - Acme".to_string(),
                caminho: "MCP/Jira - Acme.md".to_string(),
                campos,
            }],
        );

        let mut tools = BTreeMap::new();
        tools.insert(
            "jira_get_issue".to_string(),
            ToolApi {
                id: "jira_get_issue".to_string(),
                titulo: "Get Issue".to_string(),
                descricao: "GET /rest/api/3/issue/{key}. Lê um ticket.".to_string(),
                categoria: "Jira Cloud".to_string(),
                efeito: "leitura".to_string(),
                schema: json!({
                    "type": "object",
                    "properties": {
                        "instance": { "type": "string" },
                        "key": { "type": "string" },
                        "fields": { "type": "string" },
                        "max_chars": { "type": "integer" }
                    },
                    "required": ["instance", "key"]
                }),
                request_id: Some("req_get_issue".to_string()),
                service_tag: Some("atlassian/instance".to_string()),
                service_param: Some("instance".to_string()),
                service_exclude_tag: None,
                response_fields: None,
                grava: false,
            },
        );

        let mut requisicoes = BTreeMap::new();
        requisicoes.insert(
            "req_get_issue".to_string(),
            RequisicaoDb {
                id: "req_get_issue".to_string(),
                titulo: "Get Issue".to_string(),
                metodo: "GET".to_string(),
                path: "/rest/api/3/issue/{{param:key}}".to_string(),
                categoria: Some("Issues".to_string()),
                grava: false,
                descricao: "```http\nGET {{service.url}}/rest/api/3/issue/{{param:key}}\n```"
                    .to_string(),
            },
        );

        let catalogo = CatalogoApi {
            tools,
            requisicoes,
            instancias_por_tag,
            avisos: Vec::new(),
        };

        let resumo = montar_resumo_catalogo_api(&pasta_cofre, &pacotes, &catalogo, None);
        assert_eq!(resumo.pacotes.len(), 1);
        assert_eq!(resumo.pacotes[0].nome, "Jira Cloud");
        assert_eq!(resumo.pacotes[0].arquivo, "MCP/Jira Cloud/tools.db");
        assert_eq!(resumo.pacotes[0].total_tools, 1);

        assert_eq!(resumo.instancias.len(), 1);
        let inst = &resumo.instancias[0];
        assert_eq!(inst.id, "Acme");
        assert!(inst.tags.contains(&"atlassian/instance".to_string()));
        assert!(inst.tags.contains(&"atlassian/instance/prod".to_string()));
        let campo_token = inst
            .campos
            .iter()
            .find(|c| c.nome == "auth_token")
            .expect("auth_token");
        assert!(campo_token.oculto);
        assert!(campo_token.valor.is_empty());
        let campo_cred = inst
            .campos
            .iter()
            .find(|c| c.nome == "credencial")
            .expect("credencial");
        assert!(!campo_cred.oculto);
        assert_eq!(campo_cred.valor, "{{basic:ACME_BASIC}}");

        assert_eq!(resumo.tools.len(), 1);
        let t = &resumo.tools[0];
        assert_eq!(t.metodo.as_deref(), Some("GET"));
        assert_eq!(t.path.as_deref(), Some("/rest/api/3/issue/{{param:key}}"));
        assert_eq!(t.obrigatorios, vec!["instance", "key"]);

        assert_eq!(resumo.requests.len(), 1);
        assert_eq!(resumo.requests[0].tools_vinculadas, vec!["jira_get_issue"]);
    }
}

/// Medição do resumo do catálogo com o cofre real (somente leitura) e segredos fictícios.
/// Rode com `AIE_COFRE_MEDICAO=<pasta do cofre> cargo test -p ai-ecosystem-vault --release
/// medir_resumo_catalogo -- --ignored --nocapture`.
#[cfg(test)]
mod medicao_resumo_catalogo {
    use super::*;
    use std::time::Instant;

    fn redator_ficticio() -> Redator {
        // Dez tokens fictícios no tamanho de um token Atlassian (192 caracteres), metade com usuário.
        let entradas = (0..10)
            .map(|i| {
                let token: String = (0..192)
                    .map(|j| char::from(b'a' + ((i * 7 + j * 13) % 26) as u8))
                    .collect();
                let usuario =
                    (i % 2 == 0).then(|| Zeroizing::new(format!("usuario{i}@exemplo.invalid")));
                (Zeroizing::new(token), usuario)
            })
            .collect();
        Redator::novo(entradas, MASCARA_INSPECTOR)
    }

    #[test]
    #[ignore = "mede com o cofre real; defina AIE_COFRE_MEDICAO"]
    fn medir_resumo_catalogo() {
        let Ok(pasta) = std::env::var("AIE_COFRE_MEDICAO") else {
            return;
        };
        let pasta = PathBuf::from(pasta);
        let inicio = Instant::now();
        let (catalogo, pacotes) = CatalogoApi::carregar_com_pacotes(&pasta);
        let carga = inicio.elapsed();
        let redator = redator_ficticio();
        let inicio = Instant::now();
        let resumo = montar_resumo_catalogo_api(&pasta, &pacotes, &catalogo, Some(&redator));
        let montagem = inicio.elapsed();
        let inicio = Instant::now();
        let json = serde_json::to_string(&resumo).unwrap_or_default();
        let serializacao = inicio.elapsed();
        println!(
            "carga do catalogo: {:?} | montagem do resumo: {:?} | serializacao: {:?} ({} KB) | {} tools, {} requests, {} instancias",
            carga,
            montagem,
            serializacao,
            json.len() / 1024,
            resumo.tools.len(),
            resumo.requests.len(),
            resumo.instancias.len()
        );
    }
}
