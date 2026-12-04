// Comandos da busca com IA (AIE-61). O modelo local roda no próprio computador (llama-server em
// 127.0.0.1); as CLIs do Claude Code e do Antigravity só recebem o que a busca juntou. Nenhuma
// chave aparece aqui: a interface manda o token uma vez para o cofre de segredos e só vê o nome.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** Onde a busca procura: pastas do app, pastas indexadas, computador todo ou tudo + fontes externas. */
export type Escopo = "app" | "indexadas" | "computador" | "tudo";

/** Quem escreve a resposta: a IA local ou uma das CLIs instaladas. */
export type Motor = "local" | "claude" | "antigravity";

export interface ModeloResumo {
  id: string;
  nome: string;
  arquivo: string;
  tamanho_bytes: number;
  /** Memória recomendada (RAM, ou VRAM com placa de vídeo), em GB. */
  ram_recomendada_gb: number;
  parametros: string;
  descricao: string;
  /** Aviso de qualidade ou de idioma; nulo quando não há. */
  aviso: string | null;
  instalado: boolean;
  ativo: boolean;
  sugerido: boolean;
}

export interface Gpu {
  nome: string;
  vram_bytes: number;
}

export interface Hardware {
  ram_total_bytes: number;
  ram_livre_bytes: number;
  gpus: Gpu[];
  nucleos: number;
}

export type EtapaInstalacao = "motor" | "modelo" | "verificando" | "iniciando" | "concluido" | "erro" | "cancelado";

export interface ProgressoInstalacao {
  etapa: EtapaInstalacao;
  modelo_id: string;
  baixados: number;
  total: number;
  mensagem: string;
}

export interface EstadoMotor {
  binario_instalado: boolean;
  versao_binario: string;
  variante: "vulkan" | "cpu" | null;
  rodando: boolean;
  carregando: boolean;
  porta: number | null;
  modelo_carregado: string | null;
  erro: string | null;
}

export interface EstadoIndicePc {
  ativo: boolean;
  rodando: boolean;
  pausado: boolean;
  arquivos: number;
  com_texto: number;
  pasta_atual: string | null;
  ultima_conclusao: string | null;
  erro: string | null;
}

export interface Cli {
  instalado: boolean;
  caminho: string | null;
  versao: string | null;
}

export interface ChaveClaude {
  /** Nome do segredo no Environment Keys (nunca o valor). */
  nome: string;
  apelido: string;
  ativa: boolean;
}

export interface ConfigIndiceComputador {
  ativo: boolean;
  exclusoes: string[];
  tamanho_max_mb: number;
}

export interface ConfigInternet {
  ligada: boolean;
  servico: "duckduckgo" | "brave";
  /** Nome do segredo com a chave do serviço de busca (opcional). */
  segredo_chave: string | null;
}

/** Medição de velocidade e de exposição do raciocínio, feita uma vez com o modelo em uso (AIE-71). */
export interface MedicaoRaciocinio {
  tokens_por_segundo: number;
  /** RFC 3339. */
  medido_em: string;
  modelo_id: string;
  expoe_raciocinio: boolean;
}

export interface ConfigRaciocinio {
  /** Limite por pergunta; zero é desligado. */
  tokens_por_pergunta: number;
  medicao: MedicaoRaciocinio | null;
}

export interface ConfigBusca {
  modelo_ativo: string | null;
  motor_padrao: Motor;
  escopo_padrao: Escopo;
  chave_claude_ativa: string | null;
  indice_computador: ConfigIndiceComputador;
  internet: ConfigInternet;
  raciocinio: ConfigRaciocinio;
}

/** Situação do raciocínio da IA local para o card das Configurações (AIE-71). */
export interface EstadoRaciocinio {
  /** Limite salvo (zero: desligado; `ilimitado`: raciocínio completo). */
  limite: number;
  /** Limite que vale de verdade: zero sem GPU ou com modelo que não expõe raciocínio. */
  limite_efetivo: number;
  tem_gpu: boolean;
  gpu_nome: string | null;
  /** Medição que vale para o modelo em uso. */
  medicao: MedicaoRaciocinio | null;
  medindo: boolean;
  modelo_nome: string | null;
  niveis: number[];
  sugerido: number;
  minimo?: number;
  maximo?: number;
  passo?: number;
  ilimitado?: number;
}

export interface EstadoBusca {
  config: ConfigBusca;
  hardware: Hardware;
  catalogo: ModeloResumo[];
  motor: EstadoMotor;
  instalacao: ProgressoInstalacao | null;
  indice_pc: EstadoIndicePc;
  claude: Cli;
  antigravity: Cli;
  chaves_claude: ChaveClaude[];
  segredos_destravados: boolean;
  cofre_aberto: boolean;
  pasta_modelos: string;
  raciocinio: EstadoRaciocinio;
}

export type OrigemFonte = "cofre" | "indexadas" | "computador" | "atlassian" | "internet";

export interface LinkFonte {
  /** nota: caminho relativo ao cofre; arquivo: caminho absoluto; url: http(s). */
  tipo: "nota" | "arquivo" | "url";
  alvo: string;
}

export interface Fonte {
  /** Número citado na resposta como [n]. */
  n: number;
  origem: OrigemFonte;
  titulo: string;
  trecho: string;
  link: LinkFonte;
}

/** O que saiu do computador nesta resposta (internet, Atlassian), mostrado à pessoa. */
export interface EnvioExterno {
  destino: string;
  conteudo: string;
}

export type TipoAcao = "criar_arquivo" | "editar_arquivo" | "apagar" | "executar_comando";

/** Ação que a IA propôs. Só roda depois do sim explícito, uma por vez. */
export interface AcaoProposta {
  id: string;
  tipo: TipoAcao;
  titulo: string;
  caminho: string | null;
  /** Conteúdo exato que será gravado (criar ou editar). */
  conteudo: string | null;
  /** Conteúdo atual do arquivo (editar), para comparar. */
  conteudo_atual: string | null;
  comando: string | null;
  pasta: string | null;
  /** Alerta de segurança (por exemplo: a resposta leu conteúdo da internet). */
  alerta: string | null;
}

/** Situação de um passo do agente (uma tool chamada). */
export type EstadoPasso = "executando" | "ok" | "erro";

/**
 * Uma tool que o agente chamou. Chega pelo evento `busca-passo` quando começa e quando termina, e
 * de novo na resposta final. Argumentos e resultado já vêm mascarados (sem tokens, senhas ou
 * chaves) e o resultado vem cortado (`resultado_cortado`, com o tamanho inteiro em `resultado_total`).
 */
export interface PassoAgente {
  /** "p1", "p2"... dentro da pergunta. */
  id: string;
  /** Nome da tool (buscar_cofre, ler, propor_acao...). */
  tool: string;
  /** Uma linha com o que a tool fez (a consulta, o resultado lido...). */
  resumo: string;
  /** Argumentos em JSON identado. */
  argumentos: string;
  /** AIE-88: o JSON bruto que a IA emitiu para chamar a tool (ausente em conversas antigas). */
  consulta_ia?: string;
  /** AIE-88: o que o app de fato executou depois de preencher os padrões; nulo se nada rodou. */
  consulta_app?: string | null;
  estado: EstadoPasso;
  duracao_ms: number | null;
  resultado: string | null;
  resultado_cortado: boolean;
  resultado_total: number;
  /** O passo mandou algo para fora do computador (internet, Atlassian). */
  externo: boolean;
}

/** O que a interface precisa saber do log de uma pergunta da IA local (AIE-71). */
export interface InfoLogBusca {
  id: string;
  estado: "ao_vivo" | "concluido" | "erro";
  /** Por que a gravação falhou; nulo quando gravou. A resposta aparece normalmente. */
  erro_gravacao: string | null;
  caminho_nota: string | null;
}

export interface RespostaBusca {
  texto: string;
  fontes: Fonte[];
  enviados: EnvioExterno[];
  acoes: AcaoProposta[];
  consultas: string[];
  motor: Motor;
  avisos: string[];
  /** Tools que o agente chamou, na ordem. Vazio nas buscas sem agente (fluxo guiado, CLIs). */
  passos: PassoAgente[];
  /** Log da conversa; só a IA local grava log. */
  log?: InfoLogBusca | null;
}

export interface ResultadoAcao {
  ok: boolean;
  mensagem: string;
  saida: string | null;
}

export interface MensagemHistorico {
  papel: "usuario" | "assistente";
  texto: string;
}

export interface PedidoBusca {
  id_conversa: string;
  pergunta: string;
  escopo: Escopo;
  motor: Motor;
  historico: MensagemHistorico[];
}

/** Alteração parcial da configuração; só os campos enviados mudam. */
export interface AlteracaoConfigBusca {
  motor_padrao?: Motor;
  escopo_padrao?: Escopo;
  indice_computador?: Partial<ConfigIndiceComputador>;
  internet?: Partial<ConfigInternet>;
  /** Limite de raciocínio por pergunta (0 = desligado, 100..6000 ou 4294967295 = completo). */
  raciocinio_tokens?: number;
}

export interface EtapaBusca {
  id_conversa: string;
  texto: string;
}

export interface PassoBusca {
  id_conversa: string;
  passo: PassoAgente;
}

export const EVENTO_ETAPA = "busca-etapa";
export const EVENTO_PASSO = "busca-passo";
export const EVENTO_INSTALACAO = "busca-instalacao";
export const EVENTO_INDICE_PC = "busca-indice-pc";

export function buscaEstado(): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_estado");
}

/** Instala o motor (se faltar) e baixa o modelo em segundo plano; o progresso chega por evento. */
export function buscaInstalar(modeloId: string): Promise<void> {
  return invoke<void>("busca_instalar", { modeloId });
}

export function buscaCancelarInstalacao(): Promise<void> {
  return invoke<void>("busca_cancelar_instalacao");
}

export function buscaRemoverModelo(modeloId: string): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_remover_modelo", { modeloId });
}

/** Troca o modelo em uso (já baixado); reinicia o motor se estiver rodando. */
export function buscaAtivarModelo(modeloId: string): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_ativar_modelo", { modeloId });
}

export function buscaMotorIniciar(): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_motor_iniciar");
}

export function buscaMotorParar(): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_motor_parar");
}

export function buscaPerguntar(pedido: PedidoBusca): Promise<RespostaBusca> {
  return invoke<RespostaBusca>("busca_perguntar", { pedido });
}

export function buscaAcaoAprovar(id: string): Promise<ResultadoAcao> {
  return invoke<ResultadoAcao>("busca_acao_aprovar", { id });
}

export function buscaAcaoRecusar(id: string): Promise<void> {
  return invoke<void>("busca_acao_recusar", { id });
}

export function buscaConfigDefinir(alteracao: AlteracaoConfigBusca): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_config_definir", { alteracao });
}

/** Mede a velocidade do modelo e testa se ele expõe o raciocínio (uma vez; cerca de 10 s). */
export function buscaRaciocinioMedir(): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_raciocinio_medir");
}

/** "Tentar de novo" do log: grava o que ficou pendente numa falha de gravação. */
export function iaLocalLogRegravar(id: string): Promise<InfoLogBusca> {
  return invoke<InfoLogBusca>("ia_local_log_regravar", { id });
}

/** Para a busca em andamento da conversa: o agente encerra no próximo passo ou fecha a CLI. */
export function buscaCancelarPergunta(idConversa: string): Promise<void> {
  return invoke<void>("busca_cancelar_pergunta", { idConversa });
}

export function buscaIndicePcIniciar(): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_indice_pc_iniciar");
}

export function buscaIndicePcPausar(): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_indice_pc_pausar");
}

export function buscaIndicePcRetomar(): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_indice_pc_retomar");
}

/** Desliga o índice do computador e apaga o que foi indexado. */
export function buscaIndicePcLimpar(): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_indice_pc_limpar");
}

/** Guarda um token do `claude setup-token` cifrado no Environment Keys (precisa dos segredos destravados). */
export function buscaChaveClaudeAdicionar(apelido: string, token: string): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_chave_claude_adicionar", { apelido, token });
}

export function buscaChaveClaudeRemover(nome: string): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_chave_claude_remover", { nome });
}

/** Escolhe a chave usada pelo Claude Code (troca manual); nulo usa o login da própria CLI. */
export function buscaChaveClaudeAtivar(nome: string | null): Promise<EstadoBusca> {
  return invoke<EstadoBusca>("busca_chave_claude_ativar", { nome });
}

/** Abre no aplicativo padrão um arquivo que apareceu como fonte (fora do cofre). */
export function buscaAbrirArquivo(caminho: string): Promise<void> {
  return invoke<void>("busca_abrir_arquivo", { caminho });
}

/** Chamada do `tools_run` que não é leitura e espera a decisão da pessoa. */
export interface PedidoTool {
  id: string;
  id_conversa: string;
  tool: string;
  operacao: string;
  argumentos: string;
  alerta: string | null;
}

export function ouvirPedidosTool(aoReceber: (pedido: PedidoTool) => void): Promise<UnlistenFn> {
  return listen<PedidoTool>("busca-aprovacao-tool", (e) => aoReceber(e.payload));
}

export function buscaToolPendentes(idConversa: string): Promise<PedidoTool[]> {
  return invoke<PedidoTool[]>("busca_tool_pendentes", { idConversa });
}

/** Só o id e a decisão vão para o app: a chamada fica guardada lá desde o pedido. */
export function buscaToolDecidir(id: string, aprovado: boolean): Promise<void> {
  return invoke<void>("busca_tool_decidir", { id, aprovado });
}

/** AIE-81: uma tool pausou porque o cofre de segredos está travado. A senha não vem neste pedido. */
export interface PedidoDesbloqueio {
  id: string;
  id_conversa: string;
  tool: string;
}

export function ouvirPedidosDesbloqueio(aoReceber: (pedido: PedidoDesbloqueio) => void): Promise<UnlistenFn> {
  return listen<PedidoDesbloqueio>("busca-desbloqueio-cofre", (e) => aoReceber(e.payload));
}

/** O pedido foi resolvido (liberado aqui ou em outra tela, cancelado ou a busca parou). */
export function ouvirFimDesbloqueio(aoReceber: (id: string) => void): Promise<UnlistenFn> {
  return listen<{ id: string }>("busca-desbloqueio-cofre-fim", (e) => aoReceber(e.payload.id));
}

export function buscaDesbloqueioPendentes(idConversa: string): Promise<PedidoDesbloqueio[]> {
  return invoke<PedidoDesbloqueio[]>("busca_desbloqueio_pendentes", { idConversa });
}

/** Libera o cofre com a senha. Erro (senha errada, por exemplo) deixa o pedido esperando. */
export function buscaDesbloqueioSenha(id: string, senha: string): Promise<void> {
  return invoke<void>("busca_desbloqueio_senha", { id, senha });
}

export function buscaDesbloqueioCancelar(id: string): Promise<void> {
  return invoke<void>("busca_desbloqueio_cancelar", { id });
}

export function ouvirEtapas(aoReceber: (etapa: EtapaBusca) => void): Promise<UnlistenFn> {
  return listen<EtapaBusca>(EVENTO_ETAPA, (e) => aoReceber(e.payload));
}

/** Passos do agente (tools chamadas) da busca em andamento, ao vivo. */
export function ouvirPassos(aoReceber: (passo: PassoBusca) => void): Promise<UnlistenFn> {
  return listen<PassoBusca>(EVENTO_PASSO, (e) => aoReceber(e.payload));
}

export function ouvirInstalacao(aoReceber: (p: ProgressoInstalacao) => void): Promise<UnlistenFn> {
  return listen<ProgressoInstalacao>(EVENTO_INSTALACAO, (e) => aoReceber(e.payload));
}

export function ouvirIndicePc(aoReceber: (e: EstadoIndicePc) => void): Promise<UnlistenFn> {
  return listen<EstadoIndicePc>(EVENTO_INDICE_PC, (e) => aoReceber(e.payload));
}
