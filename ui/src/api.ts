// Chamadas ao backend Tauri. Nomes de comandos e do evento seguem o contrato do src-tauri.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

export interface EstadoServico {
  configurado: boolean;
  destravado: boolean;
  segredos_destravados: boolean;
  codigo_pendente: boolean;
  porta: number | null;
  pasta_cofre: string | null;
}

export interface Agente {
  nome: string;
  encontrado: boolean;
  caminho: string;
}

export interface ValidacaoPasta {
  existe: boolean;
  tem_obsidian: boolean;
}

/** Evento emitido pelo backend a cada mudança de estado. */
export const EVENTO_ESTADO = "estado-mudou";

export function lerEstado(): Promise<EstadoServico> {
  return invoke<EstadoServico>("estado_app");
}

export function listarAgentes(): Promise<Agente[]> {
  return invoke<Agente[]>("agentes_encontrados");
}

export function inspecionarPasta(caminho: string): Promise<ValidacaoPasta> {
  return invoke<ValidacaoPasta>("inspecionar_pasta", { caminho });
}

export function configurar(pastaCofre: string, porta: number, senha: string): Promise<EstadoServico> {
  return invoke<EstadoServico>("configurar", { pastaCofre, porta, senha });
}

export function destravar(senha: string): Promise<EstadoServico> {
  return invoke<EstadoServico>("destravar", { senha });
}

export function travar(): Promise<EstadoServico> {
  return invoke<EstadoServico>("travar");
}

export function destravarSegredos(senha: string): Promise<EstadoServico> {
  return invoke<EstadoServico>("destravar_segredos", { senha });
}

export function travarSegredos(): Promise<EstadoServico> {
  return invoke<EstadoServico>("travar_segredos");
}

/** Chama o callback a cada mudança de estado. Devolve a função que para de ouvir. */
export function aoMudarEstado(callback: (estado: EstadoServico) => void): Promise<UnlistenFn> {
  return listen<EstadoServico>(EVENTO_ESTADO, (evento) => callback(evento.payload));
}

/** Abre o seletor de pasta do Windows. Devolve null se o usuário cancelar. */
export async function escolherPasta(titulo = "Escolha a pasta do cofre"): Promise<string | null> {
  const escolha = await open({ directory: true, multiple: false, title: titulo });
  return typeof escolha === "string" ? escolha : null;
}

// ---- M1: Inspector, Configurações, políticas e aprovações ----

export interface FiltroChamadas {
  agente?: string | null;
  sessao?: string | null;
  tool?: string | null;
  texto?: string | null;
  busca?: string | null;
  destino?: string | null;
  so_erros: boolean;
  limite: number;
  antes_de_id?: number | null;
}
export interface ChamadaRegistrada {
  id: number;
  momento: string;
  agente: string | null;
  sessao: string | null;
  tool: string;
  destino: string;
  duracao_ms: number;
  erro: string | null;
  bytes_resposta: number;
  /** Estimativa aproximada de tokens da resposta (bytes / 4, para cima). */
  tokens_estimados: number;
  args?: string | null;
}
export interface ResumoUso {
  total: number;
  erros: number;
  agentes: string[];
  sessoes: string[];
  destinos: string[];
}
export interface UsoTool {
  tool: string;
  chamadas: number;
  erros: number;
  duracao_media_ms: number;
  /** Soma dos bytes das respostas no período. */
  bytes_total: number;
  /** Média de bytes por resposta. */
  bytes_media: number;
  /** Estimativa de tokens da soma das respostas (bytes / 4). */
  tokens_estimados_total: number;
  /** Estimativa de tokens por resposta (bytes médios / 4). */
  tokens_estimados_media: number;
}

/** Limite de resposta das tools, em caracteres, com o piso e o padrão (AIE-44). */
export interface LimiteResposta {
  limite: number;
  minimo: number;
  padrao: number;
}
export type Destino ="plugin" | "sombra" | "servico";
export interface RotaModulo {
  modulo: string;
  nome: string;
  destino: Destino;
  portado: boolean;
  tools: number;
}
export type AcaoPolitica = "permitir" | "aprovar" | "negar";
export interface Regra {
  id: string;
  tool: string;
  projeto: string | null;
  acao: AcaoPolitica;
  descricao: string | null;
}
export interface NovaRegra {
  tool: string;
  projeto: string | null;
  acao: AcaoPolitica;
  descricao: string | null;
}
export type AlvoMcp = "app" | "obsidian" | "outro";
export interface EntradaMcp {
  nome: string;
  url: string;
  aponta_para: AlvoMcp;
}
export interface SituacaoHook {
  settings: string;
  instalado: boolean;
  exe: string;
  exe_existe: boolean;
  nucleo_antigo: boolean;
}
export interface ClienteResumo {
  nome: string;
  agente: string;
  dica: string;
  criado_em: string;
  tem_token_plugin: boolean;
}
export type TipoAgente = "claude-code" | "antigravity" | "grok-build";
export interface SaudeAgente {
  agente: TipoAgente;
  nome: string;
  config: string;
  config_existe: boolean;
  entradas: EntradaMcp[];
  hook: SituacaoHook | null;
  cliente: ClienteResumo | null;
  erro: string | null;
}
export interface ResultadoArquivo {
  caminho: string;
  situacao: string;
}
export interface PedidoAprovacao {
  id: string;
  tool: string;
  agente: string;
  sessao: string;
  projeto: string | null;
  resumo_args: string;
  criado_em: string;
}
export interface AprovacaoDecidida {
  pedido: PedidoAprovacao;
  decisao: "aprovado" | "recusado" | "expirado";
  decidido_em: string;
}
export type Tela = "status" | "inspector" | "aprovacoes" | "segredos" | "configuracoes";

export const EVENTO_APROVACAO = "aprovacao-pedida";
export const EVENTO_NOTIFICACAO_APP = "notificacao-app";
export const EVENTO_NAVEGAR = "navegar";

export interface NotificacaoApp {
  id: string;
  titulo: string;
  mensagem: string;
  tipo: "info" | "sucesso" | "aviso" | "erro";
  agente: string;
  sessao: string;
  criadoEm: string;
}

export function listarChamadas(filtro: FiltroChamadas): Promise<ChamadaRegistrada[]> {
  // No Rust, `texto` é apelido (alias) de `busca`: mandar os dois faz o serde recusar o
  // filtro com "duplicate field `busca`". Vai só `busca`.
  const { texto, ...resto } = filtro;
  return invoke<ChamadaRegistrada[]>("listar_chamadas", {
    filtro: { ...resto, busca: texto ?? filtro.busca ?? null },
  });
}
export function resumoUso(): Promise<ResumoUso> {
  return invoke<ResumoUso>("resumo_uso");
}
export function limparChamadasInspector(): Promise<number> {
  return invoke<number>("limpar_historico_chamadas");
}
export function usoPorTool(dias: number): Promise<UsoTool[]> {
  return invoke<UsoTool[]>("uso_por_tool", { dias });
}
export function listarRotas(): Promise<RotaModulo[]> {
  return invoke<RotaModulo[]>("listar_rotas");
}
export function definirRota(modulo: string, destino: Destino): Promise<RotaModulo[]> {
  return invoke<RotaModulo[]>("definir_rota", { modulo, destino });
}
export function listarRegras(): Promise<Regra[]> {
  return invoke<Regra[]>("listar_regras");
}
export function adicionarRegra(regra: NovaRegra): Promise<Regra[]> {
  return invoke<Regra[]>("adicionar_regra", { regra });
}
export function editarRegra(id: string, regra: NovaRegra): Promise<Regra[]> {
  return invoke<Regra[]>("editar_regra", { id, regra });
}
export function removerRegra(id: string): Promise<Regra[]> {
  return invoke<Regra[]>("remover_regra", { id });
}
export function saudeAgentes(): Promise<SaudeAgente[]> {
  return invoke<SaudeAgente[]>("saude_agentes");
}
export function apontarAgente(agente: TipoAgente): Promise<SaudeAgente[]> {
  return invoke<SaudeAgente[]>("apontar_agente", { agente });
}
export function voltarAgente(agente: TipoAgente): Promise<SaudeAgente[]> {
  return invoke<SaudeAgente[]>("voltar_agente", { agente });
}
export function instalarHook(agente: TipoAgente): Promise<SaudeAgente[]> {
  return invoke<SaudeAgente[]>("instalar_hook", { agente });
}
export function removerHook(agente: TipoAgente): Promise<SaudeAgente[]> {
  return invoke<SaudeAgente[]>("remover_hook", { agente });
}
export function gerarDocumentacao(): Promise<ResultadoArquivo[]> {
  return invoke<ResultadoArquivo[]>("gerar_documentacao");
}
export function aprovacoesPendentes(): Promise<PedidoAprovacao[]> {
  return invoke<PedidoAprovacao[]>("aprovacoes_pendentes");
}
export function aprovacoesDecididas(): Promise<AprovacaoDecidida[]> {
  return invoke<AprovacaoDecidida[]>("aprovacoes_decididas");
}
export function decidirAprovacao(id: string, aprovado: boolean): Promise<boolean> {
  return invoke<boolean>("decidir_aprovacao", { id, aprovado });
}

export function aoPedirAprovacao(callback: (pedido: PedidoAprovacao) => void): Promise<UnlistenFn> {
  return listen<PedidoAprovacao>(EVENTO_APROVACAO, (evento) => callback(evento.payload));
}

export function aoReceberNotificacaoApp(
  callback: (notificacao: NotificacaoApp) => void,
): Promise<UnlistenFn> {
  return listen<NotificacaoApp>(EVENTO_NOTIFICACAO_APP, (evento) => callback(evento.payload));
}

const TELAS: readonly string[] = ["status", "inspector", "aprovacoes", "segredos", "configuracoes"];

export function aoNavegar(callback: (tela: Tela) => void): Promise<UnlistenFn> {
  return listen<unknown>(EVENTO_NAVEGAR, (evento) => {
    if (typeof evento.payload === "string" && TELAS.includes(evento.payload)) {
      callback(evento.payload as Tela);
    }
  });
}

// ---- M2: diferenças do modo sombra, índice do cofre e pastas de projeto ----

export interface FiltroDiferencas {
  tool?: string | null;
  antes_de?: number | null;
  limite?: number | null;
}
export interface DiferencaRegistrada {
  id: number;
  momento: string;
  agente: string | null;
  sessao: string | null;
  tool: string;
  args: string;
  resumo: string;
  plugin: string;
  servico: string;
}
export interface ResumoDiferencaTool {
  tool: string;
  total: number;
  ultima: string;
}
export interface DetalheVaultSearch {
  notas: number;
  arquivos: number;
  pronto: boolean;
  ultima_atualizacao: string | null;
  erro: string | null;
}
export interface EstadoModuloNativo {
  modulo: string;
  nome: string;
  aberto: boolean;
  erro: string | null;
  detalhe: Record<string, unknown>;
}
export interface SituacaoPastaProjeto {
  caminho: string;
  existe: boolean;
  eh_diretorio: boolean;
  tem_git: boolean;
}
export interface PastasProjeto {
  automatico: boolean;
  pastas: string[];
  pasta_mae?: string | null;
  situacoes?: SituacaoPastaProjeto[];
}

export function listarDiferencas(filtro: FiltroDiferencas): Promise<DiferencaRegistrada[]> {
  return invoke<DiferencaRegistrada[]>("listar_diferencas", { filtro });
}
export function resumoDiferencas(): Promise<ResumoDiferencaTool[]> {
  return invoke<ResumoDiferencaTool[]>("resumo_diferencas");
}
export function estadoModulosNativos(): Promise<EstadoModuloNativo[]> {
  return invoke<EstadoModuloNativo[]>("estado_modulos_nativos");
}
export function reconstruirIndiceCofre(): Promise<EstadoModuloNativo[]> {
  return invoke<EstadoModuloNativo[]>("reconstruir_indice_cofre");
}
export function lerPastasProjeto(): Promise<PastasProjeto> {
  return invoke<PastasProjeto>("pastas_projeto");
}
export function inspecionarPastaProjeto(caminho: string): Promise<SituacaoPastaProjeto> {
  return invoke<SituacaoPastaProjeto>("inspecionar_pasta_projeto", { caminho });
}
export function definirPastasProjeto(pastas: string[] | null): Promise<PastasProjeto> {
  return invoke<PastasProjeto>("definir_pastas_projeto", { pastas });
}

// ---- AIE-9: pastas indexadas ----

/** Situação de uma pasta indexada (o enum `StatusPasta` do índice). */
export type StatusPastaIndexada = "aguardando" | "indexando" | "pronto" | "limite" | "erro";

export interface EstadoPastaIndexada {
  caminho: string;
  status: StatusPastaIndexada;
  arquivos: number;
  erro: string | null;
  ultima_atualizacao: string | null;
}

export function lerPastasIndexadas(): Promise<EstadoPastaIndexada[]> {
  return invoke<EstadoPastaIndexada[]>("pastas_indexadas");
}
export function adicionarPastaIndexada(caminho: string): Promise<EstadoPastaIndexada[]> {
  return invoke<EstadoPastaIndexada[]>("adicionar_pasta_indexada", { caminho });
}
export function removerPastaIndexada(caminho: string): Promise<EstadoPastaIndexada[]> {
  return invoke<EstadoPastaIndexada[]>("remover_pasta_indexada", { caminho });
}
export function reindexarPastaIndexada(caminho: string): Promise<EstadoPastaIndexada[]> {
  return invoke<EstadoPastaIndexada[]>("reindexar_pasta_indexada", { caminho });
}

/** Texto do erro para mostrar ao usuário. */
export function mensagemDeErro(erro: unknown): string {
  if (typeof erro === "string") return erro;
  if (erro instanceof Error) return erro.message;
  return "Algo deu errado. Tente de novo.";
}

// ---- M3: cofre de segredos (Environment Keys) ----

export type TipoSegredo = "token" | "basic" | "bearer" | "header" | "env";
export type AprovacaoSegredo = "never" | "writes" | "always";

export interface SegredoResumo {
  nome: string;
  tipo: TipoSegredo;
  tem_usuario: boolean;
  descricao: string;
  hosts_permitidos: string[];
  qualquer_host: boolean;
  acesso_total: boolean;
  http_localhost: boolean;
  posicao_url: boolean;
  posicao_corpo: boolean;
  aprovacao: AprovacaoSegredo;
  criado_em: string;
  atualizado_em: string;
  usado_em: string | null;
}

export interface NovoSegredo {
  nome: string;
  tipo: TipoSegredo;
  usuario: string | null;
  valor: string;
  descricao: string;
  hosts_permitidos: string[];
  qualquer_host: boolean;
  acesso_total: boolean;
  http_localhost: boolean;
  posicao_url: boolean;
  posicao_corpo: boolean;
  aprovacao: AprovacaoSegredo;
}

export interface AlteracaoSegredo {
  tipo?: TipoSegredo;
  usuario?: string | null;
  valor?: string;
  descricao?: string;
  hosts_permitidos?: string[];
  qualquer_host?: boolean;
  acesso_total?: boolean;
  http_localhost?: boolean;
  posicao_url?: boolean;
  posicao_corpo?: boolean;
  aprovacao?: AprovacaoSegredo;
}

export type TipoValor = "texto" | "numero" | "url" | "email" | "json" | "senha";

export interface ValorResumo {
  nome: string;
  tipo: TipoValor;
  descricao: string;
  hosts_permitidos: string[];
  criado_por: string | null;
  criado_em: string;
  atualizado_em: string;
  usado_em: string | null;
}

export interface NovoValor {
  nome: string;
  tipo: TipoValor;
  valor: string;
  descricao: string;
  hosts_permitidos: string[];
}

export interface AlteracaoValor {
  tipo?: TipoValor;
  valor?: string;
  descricao?: string;
  hosts_permitidos?: string[];
}

export interface EstadoSegredos {
  aberto: boolean;
  erro: string | null;
  segredos: number;
  valores: number;
  agrupamentos: number;
  pacotes: number;
  tools_api: number;
  instancias: number;
  plugin_tem_cofre: boolean;
  codigo_pendente: boolean;
}

export interface RelatorioImportacao {
  segredos_importados: number;
  valores_importados: number;
  ignorados: string[];
}

export interface PedidoSegredo {
  id: string;
  nome_sugerido: string | null;
  tipo_sugerido: string | null;
  dominios_sugeridos: string[];
  descricao: string | null;
  agente: string;
  criado_em: string;
}

export const EVENTO_SEGREDO_PEDIDO = "segredo-pedido";

export function aoPedirSegredo(callback: (pedido: PedidoSegredo) => void): Promise<UnlistenFn> {
  return listen<PedidoSegredo>(EVENTO_SEGREDO_PEDIDO, (evento) => callback(evento.payload));
}

export function estadoSegredos(): Promise<EstadoSegredos> {
  return invoke<EstadoSegredos>("estado_segredos");
}

export interface PacoteApiResumo {
  id: string;
  nome: string;
  versao: string;
  app: string;
  tag: string;
  service_tag: string | null;
  service_param: string | null;
  pasta: string | null;
  arquivo: string;
  total_tools: number;
}

export interface CampoInstanciaResumo {
  nome: string;
  valor: string;
  oculto: boolean;
}

export interface InstanciaResumo {
  id: string;
  nome: string;
  caminho: string;
  tags: string[];
  campos: CampoInstanciaResumo[];
}

export interface ToolApiResumo {
  id: string;
  titulo: string;
  descricao: string;
  categoria: string;
  efeito: string;
  grava: boolean;
  request_id: string | null;
  metodo?: string | null;
  path?: string | null;
  service_tag: string | null;
  service_param?: string | null;
  parametros: string[];
  obrigatorios?: string[];
}

export interface RequestApiResumo {
  id: string;
  titulo: string;
  metodo: string;
  path: string;
  categoria: string | null;
  grava: boolean;
  descricao: string;
  tools_vinculadas?: string[];
}

export interface CatalogoApiResumo {
  pacotes?: PacoteApiResumo[];
  instancias: InstanciaResumo[];
  tools: ToolApiResumo[];
  requests: RequestApiResumo[];
  avisos: string[];
}

/**
 * O backend devolve o resumo já serializado (cache em JSON, AIE-52). O Tauri entrega o corpo
 * JSON como objeto; se chegar texto, ele é lido aqui.
 */
export function lerResumoCatalogo(bruto: unknown): CatalogoApiResumo {
  const dados = (typeof bruto === "string" ? JSON.parse(bruto) : bruto) as Partial<CatalogoApiResumo>;
  return {
    pacotes: dados?.pacotes ?? [],
    instancias: dados?.instancias ?? [],
    tools: dados?.tools ?? [],
    requests: dados?.requests ?? [],
    avisos: dados?.avisos ?? [],
  };
}

/** Resumo do catálogo de API vindo do cache do backend (só a primeira chamada monta o resumo). */
export async function catalogoApiResumo(): Promise<CatalogoApiResumo> {
  return lerResumoCatalogo(await invoke<unknown>("catalogo_api_resumo"));
}

/** `true` quando um pacote `.db` ou uma nota mudou desde a última carga do catálogo. */
export function catalogoApiDesatualizado(): Promise<boolean> {
  return invoke<boolean>("catalogo_api_desatualizado");
}

/** Relê pacotes e notas de instância do disco e devolve o resumo novo. */
export async function recarregarCatalogoApi(): Promise<CatalogoApiResumo> {
  return lerResumoCatalogo(await invoke<unknown>("recarregar_catalogo_api"));
}

export function listarSegredos(): Promise<SegredoResumo[]> {
  return invoke<SegredoResumo[]>("listar_segredos");
}

export function criarSegredo(novo: NovoSegredo): Promise<void> {
  return invoke<void>("criar_segredo", { novo });
}

export function editarSegredo(nome: string, alteracao: AlteracaoSegredo): Promise<void> {
  return invoke<void>("editar_segredo", { nome, alteracao });
}

export function removerSegredo(nome: string): Promise<boolean> {
  return invoke<boolean>("remover_segredo", { nome });
}

export function listarValores(): Promise<ValorResumo[]> {
  return invoke<ValorResumo[]>("listar_valores");
}

export function criarValor(novo: NovoValor): Promise<void> {
  return invoke<void>("criar_valor", { novo });
}

export function editarValor(nome: string, alteracao: AlteracaoValor): Promise<void> {
  return invoke<void>("editar_valor", { nome, alteracao });
}

export function removerValor(nome: string): Promise<boolean> {
  return invoke<boolean>("remover_valor", { nome });
}

export function importarSegredosPlugin(senhaPlugin: string): Promise<RelatorioImportacao> {
  return invoke<RelatorioImportacao>("importar_segredos_plugin", { senhaPlugin });
}

export function codigoRecuperacaoPendente(): Promise<string | null> {
  return invoke<string | null>("codigo_recuperacao_pendente");
}

export function confirmarCodigoRecuperacao(): Promise<EstadoServico> {
  return invoke<EstadoServico>("confirmar_codigo_recuperacao");
}

export function salvarCodigoRecuperacao(codigo: string): Promise<boolean> {
  return invoke<boolean>("salvar_codigo_recuperacao", { codigo });
}

export function gerarNovoCodigoRecuperacao(): Promise<string> {
  return invoke<string>("gerar_novo_codigo_recuperacao");
}

export function trocarSenha(atual: string, nova: string): Promise<void> {
  return invoke<void>("trocar_senha", { atual, nova });
}

export function recuperarSenha(codigo: string, nova: string): Promise<number> {
  return invoke<number>("recuperar_senha", { codigo, nova });
}

export function pedidosSegredoPendentes(): Promise<PedidoSegredo[]> {
  return invoke<PedidoSegredo[]>("pedidos_segredo_pendentes");
}

export function responderPedidoSegredo(id: string, resposta: NovoSegredo | null): Promise<boolean> {
  return invoke<boolean>("responder_pedido_segredo", { id, resposta });
}

// ---- M5: gerenciador de logs (AI Log Manager) ----

export type ModoLogs = "ativo" | "observar";

export interface ConfigLogs {
  modo: ModoLogs;
  observar_arquivos: boolean;
  debounce_segundos: number;
  pastas_acompanhadas: string[];
  raiz_projetos: string;
  pasta_logs_projeto: string;
  pasta_claude: string | null;
  reconciliar_ultimos_dias: number;
}

export interface SituacaoHooksLogs {
  settings: string;
  instalado: boolean;
  exe: string;
  exe_existe: boolean;
  plugin_antigo: boolean;
}

export interface EstadoLogs {
  rota: string;
  ativo: boolean;
  modo: string;
  observando: boolean;
  rastreadas: number;
  ignoradas: number;
  ultima_reconciliacao: string | null;
  ultimo_erro: string | null;
  pasta_saida: string | null;
  hooks: SituacaoHooksLogs;
}

export interface RelatorioReconciliacao {
  verificadas: number;
  criadas: number;
  atualizadas: number;
  ignoradas: number;
  entradas_adicionadas: number;
  erros: string[];
}

export function lerEstadoLogs(): Promise<EstadoLogs> {
  return invoke<EstadoLogs>("estado_logs");
}

export function lerConfigLogs(): Promise<ConfigLogs> {
  return invoke<ConfigLogs>("config_logs");
}

export function salvarConfigLogs(config: ConfigLogs): Promise<ConfigLogs> {
  return invoke<ConfigLogs>("definir_config_logs", { config });
}

export function lerHooksLogs(): Promise<SituacaoHooksLogs> {
  return invoke<SituacaoHooksLogs>("situacao_hooks_logs");
}

export function instalarHooksLogs(): Promise<SituacaoHooksLogs> {
  return invoke<SituacaoHooksLogs>("instalar_hooks_logs");
}

export function removerHooksLogs(): Promise<SituacaoHooksLogs> {
  return invoke<SituacaoHooksLogs>("remover_hooks_logs");
}

export function reconciliarLogs(forcar: boolean): Promise<RelatorioReconciliacao> {
  return invoke<RelatorioReconciliacao>("reconciliar_logs", { forcar });
}

// ---- M6: scripts, skills e perfil Sobre mim (AI Ecosystem Scripts) ----

export type LinguagemScript = "python" | "node" | "bash" | "powershell";
export type AgenteHookInicio = "claude" | "antigravity";

export interface ConfigScripts {
  restricoes_ligadas: boolean;
  pastas_permitidas: string[];
  timeout_maximo_segundos: number;
  interpretadores: Record<string, string>;
  skills_automaticas: boolean;
  perfil_ativo: boolean;
  perfil_pasta: string;
  perfil_moc: string;
  perfil_excluir: string[];
  perfil_limite_caracteres: number;
  debounce_segundos: number;
  importou_do_plugin: boolean;
}

export interface SituacaoHookInicio {
  settings: string;
  instalado: boolean;
  exe: string;
  exe_existe: boolean;
  scripts_antigos: boolean;
}

export interface SituacoesHooksInicio {
  claude: SituacaoHookInicio;
  antigravity: SituacaoHookInicio;
}

export interface EstadoScripts {
  rota: string;
  ativo: boolean;
  restricoes_ligadas: boolean;
  pastas_permitidas: string[];
  timeout_maximo_segundos: number;
  importado_do_plugin: boolean;
  scripts: number;
  skills_ativas: number;
  observando: boolean;
  ultima_sincronizacao: string | null;
  ultimo_relatorio: {
    mudancas: string[];
    erros: string[];
  };
  ultimo_erro: string | null;
  interpretadores: Record<string, string | null>;
  hooks: SituacoesHooksInicio;
}

export interface ScriptListado {
  caminho: string;
  linguagem: LinguagemScript;
}

export interface RelatorioSkills {
  mudancas: string[];
  erros: string[];
  ativas: number;
}

export function lerEstadoScripts(): Promise<EstadoScripts> {
  return invoke<EstadoScripts>("estado_scripts");
}

export function lerConfigScripts(): Promise<ConfigScripts> {
  return invoke<ConfigScripts>("config_scripts");
}

export function salvarConfigScripts(config: ConfigScripts): Promise<ConfigScripts> {
  return invoke<ConfigScripts>("definir_config_scripts", { config });
}

export function listarScriptsPermitidos(): Promise<ScriptListado[]> {
  return invoke<ScriptListado[]>("listar_scripts_permitidos");
}

export function sincronizarSkillsAgora(): Promise<RelatorioSkills> {
  return invoke<RelatorioSkills>("sincronizar_skills_agora");
}

export function lerHooksInicio(): Promise<SituacoesHooksInicio> {
  return invoke<SituacoesHooksInicio>("situacao_hooks_inicio");
}

export function instalarHookInicio(agente: AgenteHookInicio): Promise<SituacoesHooksInicio> {
  return invoke<SituacoesHooksInicio>("instalar_hook_inicio", { agente });
}

export function removerHookInicio(agente: AgenteHookInicio): Promise<SituacoesHooksInicio> {
  return invoke<SituacoesHooksInicio>("remover_hook_inicio", { agente });
}

// ---- M7: quadros Kanban e moldes (AI Kanban e AI Templates) ----

export interface EstadoKanban {
  rota: string;
  quadros: number;
  tools: number;
  ultimo_erro: string | null;
}

export interface ConfigKanban {
  pasta_dos_cards: string | null;
  usuario_ativo: string | null;
  ler_dados_do_plugin: boolean;
  /** Texto do botão "Agents" do ticket; null usa o texto padrão do app. */
  prompt_agente_ticket: string | null;
  /** Texto do botão "Agents" da coluna; null usa o texto padrão do app. */
  prompt_agente_coluna: string | null;
  /** Texto do botão "Agents" do board; null usa o texto padrão do app. */
  prompt_agente_board: string | null;
}

export interface ProblemaMolde {
  nota: string;
  mensagem: string;
}

export interface EstadoTemplates {
  rota: string;
  moldes: number;
  problemas: ProblemaMolde[];
  ultimo_erro: string | null;
}

export interface ConfigTemplates {
  pasta_dos_moldes: string | null;
  regra_de_colisao: string | null;
  pastas_de_imagem: string[] | null;
  limite_base64_mb: number | null;
  links_markdown_classicos: boolean | null;
  formato_data_padrao: string | null;
  idioma_datas: string | null;
  ler_dados_do_plugin: boolean;
}

export function lerEstadoKanban(): Promise<EstadoKanban> {
  return invoke<EstadoKanban>("estado_kanban");
}

export function lerConfigKanban(): Promise<ConfigKanban> {
  return invoke<ConfigKanban>("config_kanban");
}

export function salvarConfigKanban(config: ConfigKanban): Promise<ConfigKanban> {
  return invoke<ConfigKanban>("definir_config_kanban", { config });
}

// ---- Animações de agentes e tools MCP ----

export type FaseToolMcp = "inicio" | "fim";
export type CategoriaToolMcp = "busca" | "notas" | "kanban" | "api" | "scripts" | "outro";

export interface EventoToolMcp {
  id: string;
  fase: FaseToolMcp;
  agente: string;
  agenteId: string;
  sessao: string;
  tool: string;
  modulo?: string;
  categoria: CategoriaToolMcp;
  resumo?: string;
  caminhoQuadro?: string;
  caminhoTicket?: string;
  coluna?: string;
  sucesso?: boolean;
  duracaoMs?: number;
}

export interface ConfigAnimacoes {
  global: boolean;
  kanban: boolean;
  busca: boolean;
  notas: boolean;
  tool_kanban: boolean;
  api: boolean;
  scripts: boolean;
  outras_tools: boolean;
}

export const EVENTO_TOOL_MCP = "tool-mcp-evento";
export const EVENTO_ANIMACOES_CONFIG = "animacoes-config-mudou";

export function lerLimiteResposta(): Promise<LimiteResposta> {
  return invoke<LimiteResposta>("limite_resposta");
}

/** Grava o limite de resposta; o app aplica na hora à paginação (`_pagina`). */
export function salvarLimiteResposta(limite: number): Promise<LimiteResposta> {
  return invoke<LimiteResposta>("definir_limite_resposta", { limite });
}

export function lerConfigAnimacoes(): Promise<ConfigAnimacoes> {
  return invoke<ConfigAnimacoes>("config_animacoes");
}

export function salvarConfigAnimacoes(config: ConfigAnimacoes): Promise<ConfigAnimacoes> {
  return invoke<ConfigAnimacoes>("definir_config_animacoes", { config });
}

/** Ordem salva dos ícones da barra de módulos (vazia: ordem padrão). */
export function lerOrdemModulos(): Promise<string[]> {
  return invoke<string[]>("ordem_modulos");
}

/** Grava a ordem dos ícones da barra de módulos nas configurações do app; devolve a ordem gravada. */
export function salvarOrdemModulos(ordem: string[]): Promise<string[]> {
  return invoke<string[]>("definir_ordem_modulos", { ordem });
}

export function aoReceberEventoToolMcp(
  callback: (evento: EventoToolMcp) => void,
): Promise<UnlistenFn> {
  return listen<EventoToolMcp>(EVENTO_TOOL_MCP, (evento) => callback(evento.payload));
}

export function aoMudarConfigAnimacoes(
  callback: (config: ConfigAnimacoes) => void,
): Promise<UnlistenFn> {
  return listen<ConfigAnimacoes>(EVENTO_ANIMACOES_CONFIG, (evento) => callback(evento.payload));
}

export function lerEstadoTemplates(): Promise<EstadoTemplates> {
  return invoke<EstadoTemplates>("estado_templates");
}

export function lerConfigTemplates(): Promise<ConfigTemplates> {
  return invoke<ConfigTemplates>("config_templates");
}

export function salvarConfigTemplates(config: ConfigTemplates): Promise<ConfigTemplates> {
  return invoke<ConfigTemplates>("definir_config_templates", { config });
}

// Aparência e temas (M10).

export const EVENTO_APARENCIA = "aparencia-mudou";

export type ModoTema = "sistema" | "claro" | "escuro";

export interface Aparencia {
  tema: string;
  modo: ModoTema;
  trechos_ativos: string[];
}

export interface TrechoCss {
  nome: string;
  css: string;
}

export interface AparenciaAtiva {
  aparencia: Aparencia;
  css_tema: string;
  trechos: TrechoCss[];
}

export interface ManifestoTema {
  nome: string;
  autor: string;
  versao: string;
  modos: string[];
  descricao: string;
}

export type OrigemTema = "padrao" | "incluido" | "instalado";

export interface TemaListado {
  id: string;
  manifesto: ManifestoTema;
  origem: OrigemTema;
  amostra_claro: string[];
  amostra_escuro: string[];
}

export interface TemaIgnorado {
  pasta: string;
  motivo: string;
}

export interface ListaTemas {
  temas: TemaListado[];
  ignorados: TemaIgnorado[];
}

export type MapaVariaveis = Record<string, string>;

export interface VariaveisTema {
  comuns: MapaVariaveis;
  claro: MapaVariaveis;
  escuro: MapaVariaveis;
}

export interface NovoTema {
  nome: string;
  autor: string;
  comuns: MapaVariaveis;
  claro: MapaVariaveis;
  escuro: MapaVariaveis;
}

export interface Trecho {
  nome: string;
  ativo: boolean;
  tamanho_bytes: number;
  erro: string | null;
}

/** Lê a aparência gravada com o CSS do tema e dos trechos ativos. */
export function lerAparencia(): Promise<AparenciaAtiva> {
  return invoke<AparenciaAtiva>("aparencia_atual");
}

/** Lista os temas disponíveis e os ignorados. */
export function listarTemas(): Promise<ListaTemas> {
  return invoke<ListaTemas>("listar_temas");
}

/** Grava a aparência escolhida e devolve o resultado aplicado. */
export function definirAparencia(aparencia: Aparencia): Promise<AparenciaAtiva> {
  return invoke<AparenciaAtiva>("definir_aparencia", { aparencia });
}

/** Instala um tema a partir de uma pasta. */
export function instalarTema(pasta: string): Promise<TemaListado> {
  return invoke<TemaListado>("instalar_tema", { pasta });
}

/** Remove um tema instalado e devolve a aparência resultante. */
export function removerTema(id: string): Promise<AparenciaAtiva> {
  return invoke<AparenciaAtiva>("remover_tema", { id });
}

/** Lê as variáveis CSS de um tema. */
export function variaveisTema(id: string): Promise<VariaveisTema> {
  return invoke<VariaveisTema>("variaveis_tema", { id });
}

/** Salva um tema criado no editor visual. */
export function salvarTema(tema: NovoTema, sobrescrever: boolean): Promise<TemaListado> {
  return invoke<TemaListado>("salvar_tema", { tema, sobrescrever });
}

/** Exporta um tema para o destino e devolve o caminho criado. */
export function exportarTema(id: string, destino: string): Promise<string> {
  return invoke<string>("exportar_tema", { id, destino });
}

/** Lista os trechos CSS da pasta de trechos. */
export function listarTrechos(): Promise<Trecho[]> {
  return invoke<Trecho[]>("listar_trechos");
}

/** Abre a pasta de trechos CSS no Explorer. */
export function abrirPastaTrechos(): Promise<void> {
  return invoke<void>("abrir_pasta_trechos");
}

/** Escuta mudanças de aparência vindas do app. */
export function aoMudarAparencia(callback: (ativa: AparenciaAtiva) => void): Promise<UnlistenFn> {
  return listen<AparenciaAtiva>(EVENTO_APARENCIA, (evento) => callback(evento.payload));
}

/** Caminhos relativos padrão dentro do cofre (AIE-165 / LANC-6). */
export interface ConfigCaminhosCofre {
  projetos: string;
  logs: string;
  anexos: string;
  perfil_pasta: string;
  perfil_moc: string;
  prefixos_jira: string;
}

export function lerCaminhosCofre(): Promise<ConfigCaminhosCofre> {
  return invoke<ConfigCaminhosCofre>("ler_caminhos_cofre");
}

export function salvarCaminhosCofre(caminhos: ConfigCaminhosCofre): Promise<ConfigCaminhosCofre> {
  return invoke<ConfigCaminhosCofre>("salvar_caminhos_cofre", { caminhos });
}

/** Ativos de UI (`entry` e `css`) carregados de um módulo opcional instalado (ADR 0028 / LANC-7). */
export interface AtivosUiModulo {
  id: string;
  versao: string;
  js: string | null;
  css: string | null;
  item_barra_lateral: string | null;
  slots: string[];
}

export function lerAtivosUiModulo(id: string): Promise<AtivosUiModulo> {
  return invoke<AtivosUiModulo>("modulo_ativos_ui", { id });
}

export function chamarComandoModulo<T = unknown>(
  id: string,
  comando: string,
  argumentos: Record<string, unknown> = {},
): Promise<T> {
  return invoke<T>("modulo_ui_comando", { id, comando, argumentos });
}

/** Estado de uma dependência portátil (Git, Graphify) para o sino (AIE-236 / LANC-9). */
export interface EstadoDependencia {
  id: string;
  nome: string;
  motivo: string;
  obrigatoria_para: string;
  disponivel: boolean;
  versao: string | null;
  caminho: string | null;
  instalavel_no_app: boolean;
  instalando: boolean;
  progresso: number | null;
  etapa: string | null;
  erro: string | null;
}

export interface EventoProgressoDependencia {
  id: string;
  etapa: string;
  progresso: number | null;
  concluido: boolean;
  erro: string | null;
}

export function listarDependencias(incluirGraphify?: boolean): Promise<EstadoDependencia[]> {
  return invoke<EstadoDependencia[]>("dependencias_listar", { incluirGraphify });
}

export function instalarDependencia(id: string): Promise<EstadoDependencia> {
  return invoke<EstadoDependencia>("dependencias_instalar", { id });
}

export function aoMudarProgressoDependencia(
  callback: (evento: EventoProgressoDependencia) => void,
): Promise<UnlistenFn> {
  return listen<EventoProgressoDependencia>("dependencia-progresso", (e) => callback(e.payload));
}

/** Preferências de auto-update e modo desenvolvedor (LANC-10 / LANC-11). */
export interface PreferenciasSistema {
  verificar_atualizacoes_ao_abrir: boolean;
  modo_desenvolvedor: boolean;
  modo_desenvolvedor_por_env: boolean;
}

export function lerPreferenciasSistema(): Promise<PreferenciasSistema> {
  return invoke<PreferenciasSistema>("ler_preferencias_sistema");
}

export function salvarPreferenciasSistema(
  verificarAtualizacoesAoAbrir: boolean,
  modoDesenvolvedor: boolean,
): Promise<PreferenciasSistema> {
  return invoke<PreferenciasSistema>("salvar_preferencias_sistema", {
    verificarAtualizacoesAoAbrir,
    modoDesenvolvedor,
  });
}
