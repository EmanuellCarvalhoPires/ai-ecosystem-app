// Cliente dos comandos da tela Kanban (src-tauri/src/kanban.rs).
import { invoke } from "@tauri-apps/api/core";
import { chamarComando } from "../../transporte/ipc";

/** Resumo de um quadro do cofre. */
export interface ResumoQuadro {
  filePath: string;
  title: string;
  columnsCount: number;
  cardsCount: number;
  columns: string[];
  archivedCount: number;
}

/** Quadros do cofre e eventual aviso de configuração. */
export interface ListaQuadros {
  quadros: ResumoQuadro[];
  aviso: string | null;
}

/** Tipo de campo personalizado configurável para tickets. */
export type TipoCampoPersonalizado = "text" | "number" | "select" | "date" | "checkbox";

/** Definição de um campo personalizado de ticket. */
export interface CampoPersonalizado {
  id: string;
  name: string;
  type: TipoCampoPersonalizado;
  options?: string[];
  showBadge: boolean;
}

/** Skills favoritas do usuário por agente. */
export interface SkillsFavoritas {
  claude: string[];
  antigravity: string[];
}

/** Configuração efetiva da tela Kanban vinda do app. */
export interface ConfigKanbanTela {
  aviso: string | null;
  usuarioAtivo: string;
  coresEtiquetas: Record<string, string>;
  camposPersonalizados: CampoPersonalizado[];
  favoritas: SkillsFavoritas;
  exibirBadgeDescricao: boolean;
}

/** Resumo de nota do cofre para seletores de vínculos (notas comuns e logs). */
export interface NotaResumo {
  caminho: string;
  titulo: string;
  pasta: string;
  modificadoMs: number;
  trecho: string;
  tags: string[];
}

/** Resultado da busca de tickets em todos os quadros. */
export interface ResultadoBuscaTicket {
  filePath: string;
  fileTitle: string;
  key?: string;
  title: string;
  status: string;
  boardTitle: string;
  boardPath: string;
}

/** Item do checklist de um ticket. */
export interface ItemChecklist {
  id: string;
  text: string;
  completed: boolean;
}

/** Comentário de um ticket. */
export interface Comentario {
  id: string;
  author: string;
  timestamp: string;
  content: string;
}

/** Registro do histórico de um ticket. */
export interface Atividade {
  id: string;
  author: string;
  timestamp: string;
  action: string;
}

/** Arquivo anexado a um ticket. */
export interface Anexo {
  name: string;
  path: string;
}

/** Tipo de vínculo entre tickets. */
export type TipoVinculo = "relates" | "blocks" | "blocked_by" | "duplicates" | "duplicated_by";

/** Vínculo de um ticket para outro ticket. */
export interface VinculoTicket {
  type: TipoVinculo;
  target: string;
  targetPath?: string;
  targetKey?: string;
  targetTitle?: string;
  targetStatus?: string;
  targetCompleted?: boolean;
}

/** Vínculo de um ticket para uma nota, outro quadro ou log. */
export interface VinculoNota {
  link: string;
  path?: string;
}

/** Agente que carrega skills configuráveis no ticket. */
export type HarnessSkill = "claude" | "antigravity";

/** Origem onde a skill foi descoberta no disco. */
export type OrigemSkill = "user" | "plugin" | "project" | "builtin";

/** Skill descoberta no disco para Claude ou Antigravity. */
export interface SkillDescoberta {
  harness: HarnessSkill;
  name: string;
  description: string;
  origin: OrigemSkill;
  plugin?: string;
  path: string;
}

/** Skill ativada para o ticket. */
export interface SkillTicket {
  harness: HarnessSkill;
  name: string;
}

/** Vínculo do ticket com a issue de origem no Jira. */
export interface LinkJira {
  key: string;
  instance: string;
  url: string;
  status?: string;
  type?: string;
  syncedAt?: string;
}

/** Datas de um ticket. */
export interface DatasTicket {
  start?: string;
  due?: string;
  completed?: boolean;
}

/** Dados de uma nota de ticket. */
export interface Ticket {
  fileTitle: string;
  filePath: string;
  title?: string;
  key?: string;
  status: string;
  coverColor?: string;
  labels: string[];
  dates?: DatasTicket;
  members: string[];
  assignee?: string;
  customFields: Record<string, unknown>;
  description: string;
  /** Decisões, restrições e regras da demanda (AIE-56). */
  contextRules?: string;
  checklists: ItemChecklist[];
  comments: Comentario[];
  activity: Atividade[];
  attachments: Anexo[];
  links: VinculoTicket[];
  notes: VinculoNota[];
  kanbans: VinculoNota[];
  logs: VinculoNota[];
  skills: SkillTicket[];
  agentModel?: string;
  agentEffort?: string;
  jira?: LinkJira;
  archived?: boolean;
  /** Coluna em que o ticket estava ao ser arquivado (AIE-94). */
  archivedFrom?: string;
  /** Instante do arquivamento, em ISO-8601 UTC (AIE-94). */
  archivedAt?: string;
  createdAt?: string;
  updatedAt?: string;
}

/** Card de uma coluna (ticket ou texto simples). */
export interface Card {
  id: string;
  rawText: string;
  title: string;
  key?: string;
  descriptionLines?: string[];
  isTicket: boolean;
  notePath?: string;
  ticketData?: Ticket;
  archivedFrom?: string;
}

/** Coluna de um quadro. */
export interface Coluna {
  id: string;
  name: string;
  cards: Card[];
  done?: boolean;
}

/** Quadro Kanban completo. */
export interface Quadro {
  filePath: string;
  title: string;
  key?: string;
  cardCounter?: number;
  columns: Coluna[];
  /** Sempre vazio: os arquivados vêm de `kanbanListarArquivados` (AIE-94). */
  archived: Card[];
  settingsBlock?: Record<string, unknown>;
  frontmatter: Record<string, unknown>;
  rawContent: string;
}

/** Resultado da criação de um ticket. */
export interface TicketCriado {
  ticket: Ticket;
  board: Quadro;
}

/** Alterações parciais unificadas de um ticket. */
export interface PatchTicket {
  titulo?: string;
  status?: string;
  descricao?: string;
  etiquetas?: string[];
  membros?: string[];
  prazo?: string;
  concluido?: boolean;
  assignee?: string;
  datas?: DatasTicket;
  capa?: string;
  agentModel?: string;
  agentEffort?: string;
  /** Contexto e Regras do ticket; texto vazio limpa o campo. */
  contextoRegras?: string;
  camposPersonalizados?: Record<string, unknown>;
}

interface EdicaoTicketInterna {
  titulo?: string;
  status?: string;
  descricao?: string;
  etiquetas?: string[];
  membros?: string[];
  prazo?: string;
  concluido?: boolean;
  corCapa?: string;
}

interface CamposTicketInterno {
  titulo?: string;
  etiquetas?: string[];
  membros?: string[];
  assignee?: string;
  datas?: DatasTicket;
  capa?: string;
  agentModel?: string;
  agentEffort?: string;
  contextoRegras?: string;
  camposPersonalizados?: Record<string, unknown>;
}

/** Ação sobre o checklist de um ticket. */
export type AcaoChecklist = "adicionar" | "alternar" | "remover" | "renomear" | "limpar";

/** Categoria de vínculo editável na gaveta. */
export type CategoriaVinculo = "nota" | "kanban" | "log" | "ticket";

/** Status de resolução de uma referência Jira no diálogo de importação. */
export type StatusResolucaoJira = "resolvida" | "escolher" | "erro";

/** Origem ou motivo da resolução de instância Jira. */
export type OrigemResolucaoJira = "url" | "prefixo" | "ambigua" | "desconhecida";

/** Referência Jira analisada pelo backend para exibição na lista do diálogo. */
export interface LinhaReferenciaJira {
  chave: string;
  instancia: string | null;
  origem: OrigemResolucaoJira | null;
  status: StatusResolucaoJira;
  candidatas: string[];
  erro: string | null;
}

/** Retorno da importação de um ticket do Jira para o quadro. */
export interface TicketJiraImportado {
  ticket: Ticket;
  created: boolean;
}

/** Falha individual ao atualizar tickets do Jira no quadro. */
export interface FalhaAtualizacaoJira {
  key: string;
  error: string;
}

/** Resultado da atualização em lote dos tickets do Jira de um quadro. */
export interface ResultadoAtualizacaoJira {
  updated: number;
  failed: FalhaAtualizacaoJira[];
}

const LIMITE_ANEXO_BYTES = 50 * 1024 * 1024;

export function kanbanEhQuadro(caminho: string): Promise<boolean> {
  return invoke<boolean>("kanban_eh_quadro", { caminho });
}

export function kanbanConfig(): Promise<ConfigKanbanTela> {
  return invoke<ConfigKanbanTela>("kanban_config");
}

export function kanbanQuadros(): Promise<ListaQuadros> {
  return invoke<ListaQuadros>("kanban_quadros");
}

export function kanbanQuadro(caminho: string): Promise<Quadro> {
  return invoke<Quadro>("kanban_quadro", { caminho });
}

export function kanbanTicket(caminho: string, quadro: string): Promise<Ticket | null> {
  return invoke<Ticket | null>("kanban_ticket", { caminho, quadro });
}

export function kanbanBuscarTickets(consulta: string, limite = 50): Promise<ResultadoBuscaTicket[]> {
  return invoke<ResultadoBuscaTicket[]>("kanban_buscar_tickets", { consulta, limite });
}

export function kanbanListarNotas(
  consulta: string,
  tag?: string | null,
  limite = 100,
): Promise<NotaResumo[]> {
  return invoke<NotaResumo[]>("kanban_listar_notas", {
    consulta,
    tag: tag ?? null,
    limite,
  });
}

export function kanbanLinkDaColuna(quadro: string, coluna: string): Promise<string> {
  return invoke<string>("kanban_link_da_coluna", { quadro, coluna });
}

export function kanbanLerAnexo(caminho: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("kanban_ler_anexo", { caminho });
}

/** Coluna pedida na criação de um quadro (AIE-60). */
export interface ColunaNovaQuadro {
  nome: string;
  concluida: boolean;
}

/** Cria um quadro; sem `colunas`, usa as padrão. A chave de outro quadro é recusada pelo backend. */
export function kanbanCriarQuadro(
  pasta: string,
  titulo: string,
  chave?: string,
  colunas?: ColunaNovaQuadro[],
): Promise<Quadro> {
  return invoke<Quadro>("kanban_criar_quadro", {
    pasta,
    titulo,
    chave: chave ?? null,
    colunas: colunas ?? null,
  });
}

/** Nome do quadro que já usa a chave, ou null quando ela está livre (AIE-60). */
export function kanbanDonoDaChave(chave: string): Promise<string | null> {
  return invoke<string | null>("kanban_dono_da_chave", { chave });
}

export function kanbanDefinirChave(quadro: string, chave: string): Promise<Quadro> {
  return invoke<Quadro>("kanban_definir_chave", { quadro, chave });
}

export function kanbanCriarColuna(quadro: string, nome: string): Promise<Quadro> {
  return invoke<Quadro>("kanban_criar_coluna", { quadro, nome });
}

export function kanbanRenomearColuna(quadro: string, antigo: string, novo: string): Promise<Quadro> {
  return invoke<Quadro>("kanban_renomear_coluna", { quadro, antigo, novo });
}

export function kanbanMoverColuna(quadro: string, nome: string, indiceDestino: number): Promise<Quadro> {
  return invoke<Quadro>("kanban_mover_coluna", { quadro, nome, indiceDestino });
}

export function kanbanExcluirColuna(quadro: string, nome: string): Promise<Quadro> {
  return invoke<Quadro>("kanban_excluir_coluna", { quadro, nome });
}

export function kanbanColunaConcluida(quadro: string, coluna: string, concluida: boolean): Promise<Quadro> {
  return invoke<Quadro>("kanban_coluna_concluida", { quadro, coluna, concluida });
}

export function kanbanMoverCard(
  quadro: string,
  idCard: string,
  colunaDestino: string,
  indiceDestino: number,
): Promise<Quadro> {
  return invoke<Quadro>("kanban_mover_card", { quadro, idCard, colunaDestino, indiceDestino });
}

export function kanbanCriarTicket(
  quadro: string,
  coluna: string,
  titulo: string,
  descricao: string | null,
): Promise<TicketCriado> {
  return invoke<TicketCriado>("kanban_criar_ticket", { quadro, coluna, titulo, descricao });
}

export function kanbanConverterCard(quadro: string, coluna: string, titulo: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_converter_card", { quadro, coluna, titulo });
}

export function kanbanArquivarTicket(quadro: string, ticket: string): Promise<Quadro> {
  return invoke<Quadro>("kanban_arquivar_ticket", { quadro, ticket });
}

export function kanbanRestaurarTicket(quadro: string, ticket: string): Promise<Quadro> {
  return invoke<Quadro>("kanban_restaurar_ticket", { quadro, ticket });
}

function temCamposEstendidos(patch: PatchTicket): boolean {
  return (
    patch.assignee !== undefined ||
    patch.datas !== undefined ||
    patch.agentModel !== undefined ||
    patch.agentEffort !== undefined ||
    patch.contextoRegras !== undefined ||
    patch.camposPersonalizados !== undefined
  );
}

function temEdicaoBasica(patch: PatchTicket): boolean {
  return (
    patch.status !== undefined ||
    patch.descricao !== undefined ||
    patch.prazo !== undefined ||
    patch.concluido !== undefined
  );
}

function montarEdicaoBasica(patch: PatchTicket, incluirComuns: boolean): EdicaoTicketInterna {
  const edicao: EdicaoTicketInterna = {};
  if (patch.status !== undefined) edicao.status = patch.status;
  if (patch.descricao !== undefined) edicao.descricao = patch.descricao;
  if (patch.prazo !== undefined) edicao.prazo = patch.prazo;
  if (patch.concluido !== undefined) edicao.concluido = patch.concluido;
  if (incluirComuns) {
    if (patch.titulo !== undefined) edicao.titulo = patch.titulo;
    if (patch.etiquetas !== undefined) edicao.etiquetas = patch.etiquetas;
    if (patch.membros !== undefined) edicao.membros = patch.membros;
    if (patch.capa !== undefined) edicao.corCapa = patch.capa;
  }
  return edicao;
}

function montarCamposEstendidos(patch: PatchTicket): CamposTicketInterno {
  const campos: CamposTicketInterno = {};
  if (patch.titulo !== undefined) campos.titulo = patch.titulo;
  if (patch.etiquetas !== undefined) campos.etiquetas = patch.etiquetas;
  if (patch.membros !== undefined) campos.membros = patch.membros;
  if (patch.capa !== undefined) campos.capa = patch.capa;
  if (patch.assignee !== undefined) campos.assignee = patch.assignee;
  if (patch.datas !== undefined) campos.datas = patch.datas;
  if (patch.agentModel !== undefined) campos.agentModel = patch.agentModel;
  if (patch.agentEffort !== undefined) campos.agentEffort = patch.agentEffort;
  if (patch.contextoRegras !== undefined) campos.contextoRegras = patch.contextoRegras;
  if (patch.camposPersonalizados !== undefined) campos.camposPersonalizados = patch.camposPersonalizados;
  return campos;
}

/**
 * Atualiza qualquer subconjunto de campos de um ticket por uma interface única,
 * roteando internamente para `kanban_editar_ticket` e/ou `kanban_campos_ticket`.
 */
export async function kanbanAtualizarTicket(
  ticket: string,
  quadro: string,
  patch: PatchTicket,
): Promise<Ticket> {
  const basica = temEdicaoBasica(patch);
  const estendido = temCamposEstendidos(patch);

  if (basica && !estendido) {
    return chamarComando<Ticket>("kanban_editar_ticket", {
      ticket,
      quadro,
      edicao: montarEdicaoBasica(patch, true),
    });
  }

  let resultado: Ticket | undefined;
  if (basica) {
    resultado = await chamarComando<Ticket>("kanban_editar_ticket", {
      ticket,
      quadro,
      edicao: montarEdicaoBasica(patch, false),
    });
  }

  const campos = montarCamposEstendidos(patch);
  if (Object.keys(campos).length > 0 || !basica) {
    resultado = await chamarComando<Ticket>("kanban_campos_ticket", {
      ticket,
      quadro,
      campos,
    });
  }

  return resultado as Ticket;
}

export function kanbanChecklist(
  ticket: string,
  acao: AcaoChecklist,
  item: string,
  texto?: string,
): Promise<Ticket> {
  return invoke<Ticket>("kanban_checklist", {
    ticket,
    acao,
    item,
    texto: texto ?? null,
  });
}

export function kanbanComentar(ticket: string, texto: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_comentar", { ticket, texto });
}

export function kanbanEditarComentario(ticket: string, indice: number, texto: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_editar_comentario", { ticket, indice, texto });
}

export function kanbanExcluirComentario(ticket: string, indice: number): Promise<Ticket> {
  return invoke<Ticket>("kanban_excluir_comentario", { ticket, indice });
}

export async function kanbanAnexar(ticket: string, quadro: string, arquivo: File): Promise<Ticket> {
  const bytes = new Uint8Array(await arquivo.arrayBuffer());
  if (bytes.byteLength > LIMITE_ANEXO_BYTES) {
    throw new Error("O arquivo tem mais de 50 MB e não pode ser anexado.");
  }
  return invoke<Ticket>("kanban_anexar", bytes, {
    headers: {
      "x-ticket": encodeURIComponent(ticket),
      "x-quadro": encodeURIComponent(quadro),
      "x-nome": encodeURIComponent(arquivo.name),
    },
  });
}

export function kanbanRemoverAnexo(ticket: string, caminhoAnexo: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_remover_anexo", { ticket, caminhoAnexo });
}

export function kanbanAbrirAnexo(caminho: string): Promise<void> {
  return invoke<void>("kanban_abrir_anexo", { caminho });
}

export function kanbanVincularTicket(
  origem: string,
  destino: string,
  tipo: TipoVinculo,
): Promise<Ticket> {
  return invoke<Ticket>("kanban_vincular_ticket", { origem, destino, tipo });
}

export function kanbanDesvincularTicket(origem: string, destino: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_desvincular_ticket", { origem, destino });
}

export function kanbanVincularNota(
  ticket: string,
  nota: string,
  opcoes?: {
    categoria?: CategoriaVinculo;
    tipo?: TipoVinculo;
    remover?: boolean;
  },
): Promise<Ticket> {
  return invoke<Ticket>("kanban_vincular_nota", {
    ticket,
    nota,
    categoria: opcoes?.categoria ?? null,
    tipo: opcoes?.tipo ?? null,
    remover: opcoes?.remover ?? null,
  });
}

export function kanbanDesvincularNota(ticket: string, link: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_desvincular_nota", { ticket, link });
}

export function kanbanVincularKanban(ticket: string, quadro: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_vincular_kanban", { ticket, quadro });
}

export function kanbanDesvincularKanban(ticket: string, link: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_desvincular_kanban", { ticket, link });
}

export function kanbanVincularLog(ticket: string, log: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_vincular_log", { ticket, log });
}

export function kanbanDesvincularLog(ticket: string, link: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_desvincular_log", { ticket, link });
}

/** Situação de um log vinculado, tirada do transcript do agente (AIE-48). */
export type SituacaoLog = "ativo" | "finalizado" | "parado" | "indisponivel";

/** Atividade de um log: serve para manter o realce do card enquanto o agente trabalha. */
export interface AtividadeLog {
  nota: string;
  tipo?: "subagente" | "sessao";
  situacao: SituacaoLog;
  ultimaAtividadeMs?: number;
}

/** Avalia se o agente ainda escreve no transcript de cada log (caminhos de nota no cofre). */
export function kanbanAtividadeLogs(logs: string[]): Promise<AtividadeLog[]> {
  return invoke<AtividadeLog[]>("kanban_atividade_logs", { logs });
}

export function kanbanExcluirCard(quadro: string, coluna: string, idCard: string): Promise<Quadro> {
  return invoke<Quadro>("kanban_excluir_card", { quadro, coluna, idCard });
}

/** Tickets arquivados do quadro (AIE-94): vêm das notas dos tickets, do mais antigo ao mais novo. */
export function kanbanListarArquivados(quadro: string): Promise<Card[]> {
  return invoke<Card[]>("kanban_listar_arquivados", { quadro });
}

/** Tira o ticket da lista de arquivados sem devolvê-lo ao quadro (o arquivo continua na pasta). */
export function kanbanExcluirArquivado(quadro: string, ticket: string): Promise<Quadro> {
  return invoke<Quadro>("kanban_excluir_arquivado", { quadro, ticket });
}

export function kanbanSkillsListar(atualizar = false): Promise<SkillDescoberta[]> {
  return invoke<SkillDescoberta[]>("kanban_skills_listar", { atualizar });
}

export function kanbanSkillsDefinir(
  ticket: string,
  harness: HarnessSkill,
  ativar: string[],
  desativar: string[],
): Promise<Ticket> {
  return invoke<Ticket>("kanban_skills_definir", {
    ticket,
    harness,
    ativar,
    desativar,
  });
}

export function kanbanSkillsFavoritar(
  harness: HarnessSkill,
  nome: string,
  favorita: boolean,
): Promise<SkillsFavoritas> {
  return invoke<SkillsFavoritas>("kanban_skills_favoritar", {
    harness,
    nome,
    favorita,
  });
}

export function kanbanJiraResolver(texto: string): Promise<LinhaReferenciaJira[]> {
  return invoke<LinhaReferenciaJira[]>("kanban_jira_resolver", { texto });
}

export function kanbanJiraImportar(
  quadro: string,
  coluna: string,
  referencia: string,
  instancia?: string | null,
): Promise<TicketJiraImportado> {
  return invoke<TicketJiraImportado>("kanban_jira_importar", {
    quadro,
    coluna,
    referencia,
    instancia: instancia ?? null,
  });
}

export function kanbanJiraAtualizar(ticket: string, quadro: string): Promise<Ticket> {
  return invoke<Ticket>("kanban_jira_atualizar", { ticket, quadro });
}

export function kanbanJiraAtualizarTodos(quadro: string): Promise<ResultadoAtualizacaoJira> {
  return invoke<ResultadoAtualizacaoJira>("kanban_jira_atualizar_todos", { quadro });
}

export function kanbanPastaCofre(): Promise<string> {
  return invoke<string>("kanban_pasta_cofre");
}

export function kanbanAbrirUriAgente(uri: string): Promise<void> {
  return invoke<void>("kanban_abrir_uri_agente", { uri });
}

/**
 * Lê, no momento do clique, os textos de prompt personalizados do botão "Agents".
 * Se a leitura falhar, devolve vazio e o botão usa os textos padrão do app.
 */
export async function kanbanModelosPromptAgente(): Promise<{
  ticket: string | null;
  coluna: string | null;
  board: string | null;
}> {
  try {
    const cfg = await invoke<{
      prompt_agente_ticket?: string | null;
      prompt_agente_coluna?: string | null;
      prompt_agente_board?: string | null;
    }>("config_kanban");
    return {
      ticket: cfg.prompt_agente_ticket ?? null,
      coluna: cfg.prompt_agente_coluna ?? null,
      board: cfg.prompt_agente_board ?? null,
    };
  } catch {
    return { ticket: null, coluna: null, board: null };
  }
}

/** Motor disponível no chat lateral dos comentários do Kanban (AIE-74). */
export type MotorChatLateral = "claude" | "antigravity";

export type AutorMensagemChat = "usuario" | "ia";

export type StatusSugestaoAgente =
  | "aguardando_confirmacao"
  | "descartada"
  | "na_fila"
  | "entregue"
  | "sessao_ociosa";

export type MotivoEncerramentoChat = "manual" | "inatividade";

export interface SugestaoAgentePrincipal {
  id: string;
  texto: string;
  status: StatusSugestaoAgente;
  mensagem_inbox_id?: string | null;
  entregue_em_ms?: number | null;
}

export interface MensagemChatLateral {
  id: string;
  autor: AutorMensagemChat;
  texto: string;
  criada_em_ms: number;
  duracao_ms?: number | null;
  motor?: MotorChatLateral | null;
  arquivos_lidos: string[];
  sugestao_agente?: SugestaoAgentePrincipal | null;
}

export interface ConversaChatLateral {
  id: string;
  iniciada_em_ms: number;
  ultima_atividade_em_ms: number;
  motor: MotorChatLateral;
  mensagens: MensagemChatLateral[];
}

export interface ConversaEncerradaChat {
  id: string;
  titulo: string;
  resumo: string;
  motor: MotorChatLateral;
  motivo_encerramento: MotivoEncerramentoChat;
  iniciada_em_ms: number;
  encerrada_em_ms: number;
  mensagens_enviadas_agente: number;
  mensagens: MensagemChatLateral[];
}

export interface EstadoChatTicket {
  ticket_caminho: string;
  ativo: boolean;
  motor_escolhido?: MotorChatLateral | null;
  modelo_escolhido?: string | null;
  esforco_escolhido?: string | null;
  conversa_ativa?: ConversaChatLateral | null;
  conversas_encerradas: ConversaEncerradaChat[];
}

/** Pergunta do chat lateral ainda rodando em segundo plano (AIE-82). */
export interface PerguntaEmAndamentoChat {
  pergunta: string;
  iniciada_em_ms: number;
}

export interface RespostaEstadoChatLateral {
  estado: EstadoChatTicket;
  pergunta_em_andamento?: PerguntaEmAndamentoChat | null;
  motor_efetivo: MotorChatLateral;
  modelo_efetivo: string;
  esforco_efetivo: string;
  motor_automatico: boolean;
  sessao_principal_ativa: boolean;
  agente_principal_rotulo?: string | null;
  claude_disponivel: boolean;
  antigravity_disponivel: boolean;
}

export function kanbanChatObterEstado(ticketCaminho: string): Promise<RespostaEstadoChatLateral> {
  return invoke<RespostaEstadoChatLateral>("kanban_chat_obter_estado", { ticketCaminho });
}

export function kanbanChatDefinirAtivo(
  ticketCaminho: string,
  ativo: boolean,
): Promise<RespostaEstadoChatLateral> {
  return invoke<RespostaEstadoChatLateral>("kanban_chat_definir_ativo", { ticketCaminho, ativo });
}

export function kanbanChatDefinirMotor(
  ticketCaminho: string,
  motor: MotorChatLateral | null,
  modelo?: string | null,
  esforco?: string | null,
): Promise<RespostaEstadoChatLateral> {
  return invoke<RespostaEstadoChatLateral>("kanban_chat_definir_motor", {
    ticketCaminho,
    motor,
    modelo: modelo ?? null,
    esforco: esforco ?? null,
  });
}

export function kanbanChatPerguntar(
  ticketCaminho: string,
  pergunta: string,
): Promise<RespostaEstadoChatLateral> {
  return invoke<RespostaEstadoChatLateral>("kanban_chat_perguntar", { ticketCaminho, pergunta });
}

/** Caminhos dos tickets com pergunta do chat lateral em andamento (AIE-82). */
export function kanbanChatListarEmAndamento(): Promise<string[]> {
  return invoke<string[]>("kanban_chat_listar_em_andamento");
}

export function kanbanChatCancelar(ticketCaminho: string): Promise<boolean> {
  return invoke<boolean>("kanban_chat_cancelar", { ticketCaminho });
}

export function kanbanChatConfirmarSugestao(
  ticketCaminho: string,
  sugestaoId: string,
  textoEditado?: string | null,
): Promise<RespostaEstadoChatLateral> {
  return invoke<RespostaEstadoChatLateral>("kanban_chat_confirmar_sugestao", {
    ticketCaminho,
    sugestaoId,
    textoEditado: textoEditado ?? null,
  });
}

export function kanbanChatDescartarSugestao(
  ticketCaminho: string,
  sugestaoId: string,
): Promise<RespostaEstadoChatLateral> {
  return invoke<RespostaEstadoChatLateral>("kanban_chat_descartar_sugestao", {
    ticketCaminho,
    sugestaoId,
  });
}

export function kanbanChatEncerrarConversa(
  ticketCaminho: string,
  motivo?: MotivoEncerramentoChat | null,
): Promise<RespostaEstadoChatLateral> {
  return invoke<RespostaEstadoChatLateral>("kanban_chat_encerrar_conversa", {
    ticketCaminho,
    motivo: motivo ?? "manual",
  });
}
