import type { AtividadeLog } from "./apiKanban";
import {
  rotuloAcaoCard,
  type EstadoAnimacaoCard,
  type ModoAnimacaoCard,
} from "./identidadeAgente";

/*
 * AIE-48: lógica pura do realce dos cards enquanto a IA usa o Kanban.
 *
 * Cada card em que o agente mexe ganha uma "tratativa". Ela fica ligada enquanto o log
 * vinculado ao ticket estiver ativo (o agente ainda escreve no transcript). Quando o log
 * deixa de estar ativo, a tratativa termina e o card mostra o selo de conclusão. Sem log
 * vinculado (ou com log que nunca esteve ativo), vale um tempo maior depois da última tool.
 */

/** Tempo do realce depois de uma tool de leitura, comentário ou checklist (era 2,2 s). */
export const DURACAO_REALCE_MS = 7_000;
/** Tempo do realce depois de uma tool de status ou de movimento (era 2,2 s). */
export const DURACAO_REALCE_MOVER_MS = 9_000;
/** Maior tempo em que uma tool "em execução" é aceita sem o aviso de fim. */
export const LIMITE_TOOL_EM_EXECUCAO_MS = 60_000;
/** Sem log ativo: quanto tempo o card segue "trabalhando" depois da última tool. */
export const SEM_LOG_MS = 120_000;
/** Tolerância entre duas leituras do log antes de dar o trabalho por terminado. */
export const GRACA_LOG_MS = 8_000;
/** Duração do selo "concluiu" no fim da tratativa. */
export const SELO_CONCLUSAO_MS = 3_600;
/** Quantos cards recebem as animações contínuas ao mesmo tempo; os demais ficam estáticos. */
export const MAX_ANIMACOES_COMPLETAS = 6;
/** Intervalo entre as leituras do estado dos logs. */
export const INTERVALO_LOGS_MS = 4_000;
/** Intervalo do relógio que reavalia as tratativas. */
export const INTERVALO_TICK_MS = 1_000;

/** Tools que só leem: dão um realce curto e não abrem uma tratativa sozinhas. */
const FERRAMENTA_LEITURA = "kanban_get_ticket";
/** Tool que muda o status do ticket (mover de coluna, concluir). */
const FERRAMENTA_STATUS = "kanban_update_ticket";

/** Realce temporário sobreposto ao estado "trabalhando". */
export interface RealceTratativa {
  modo: ModoAnimacaoCard;
  rotulo?: string;
  ateMs: number;
}

/** Acompanhamento de um card em que a IA está atuando. */
export interface Tratativa {
  agente: string;
  /** Instante da última tool vista neste card. */
  ultimoEventoMs: number;
  /** Há uma tool iniciada e ainda sem o aviso de fim. */
  emExecucao: boolean;
  /** Aberta por uma tool de escrita: segue ligada até o fim do trabalho, não só do realce. */
  sustentada: boolean;
  realce: RealceTratativa | null;
  /** Última leitura em que algum log vinculado estava ativo. */
  vistoLogAtivoMs: number | null;
  fimMs: number | null;
  motivoFim: "log" | "tempo" | null;
}

/** Evento de tool do Kanban já reduzido ao que a tratativa precisa. */
export interface EventoTratativa {
  tool: string;
  fase: "inicio" | "fim";
  agente: string;
  /** Modo da tool segundo `modoAnimacaoParaTool`, ou null para tools sem animação própria. */
  modo: ModoAnimacaoCard | null;
}

function nova(agente: string, agora: number, sustentada: boolean): Tratativa {
  return {
    agente,
    ultimoEventoMs: agora,
    emExecucao: false,
    sustentada,
    realce: null,
    vistoLogAtivoMs: null,
    fimMs: null,
    motivoFim: null,
  };
}

/** A tool ainda conta como em execução (o aviso de fim pode se perder). */
function executandoTool(t: Tratativa, agora: number): boolean {
  return t.emExecucao && agora - t.ultimoEventoMs < LIMITE_TOOL_EM_EXECUCAO_MS;
}

/**
 * Aplica um evento de tool à tratativa do card. Uma tratativa já concluída é reaberta
 * por uma tool nova. Tools só de leitura não abrem uma tratativa sustentada.
 */
export function registrarEventoTratativa(
  atual: Tratativa | undefined,
  evento: EventoTratativa,
  agora: number,
): Tratativa {
  const leitura = evento.modo === null || evento.modo === "destaque";
  const base =
    atual && atual.fimMs === null ? atual : nova(evento.agente, agora, !leitura);
  const sustentada = base.sustentada || !leitura;
  const comum = { ...base, agente: evento.agente, ultimoEventoMs: agora, sustentada };

  if (evento.fase === "inicio") {
    if (evento.modo === null) return comum;
    const soLeitura = evento.modo === "destaque";
    return {
      ...comum,
      emExecucao: true,
      realce: {
        modo: evento.modo,
        rotulo: rotuloAcaoCard(evento.agente, soLeitura ? "trabalhando" : evento.modo),
        ateMs: agora + LIMITE_TOOL_EM_EXECUCAO_MS,
      },
    };
  }

  // Fim da tool: o comentário ou a edição viram um realce comum; só o status é "movendo".
  const moveu = evento.tool === FERRAMENTA_STATUS;
  const modoFim: ModoAnimacaoCard = moveu ? "movendo" : "destaque";
  return {
    ...comum,
    emExecucao: false,
    realce: {
      modo: modoFim,
      rotulo: rotuloAcaoCard(evento.agente, moveu ? "movendo" : "trabalhando"),
      ateMs: agora + (moveu ? DURACAO_REALCE_MOVER_MS : DURACAO_REALCE_MS),
    },
  };
}

/** Indica se a tool de leitura de ticket (sem tratativa sustentada). */
export function ehFerramentaDeLeitura(tool: string): boolean {
  return tool === FERRAMENTA_LEITURA;
}

/**
 * Reavalia a tratativa com o estado atual dos logs vinculados ao card.
 * `logsAtivos` é true quando algum log vinculado está ativo.
 */
export function avaliarTratativa(t: Tratativa, logsAtivos: boolean, agora: number): Tratativa {
  if (t.fimMs !== null) return t;

  if (!t.sustentada) {
    // Só leitura: some quando o realce curto acaba.
    const aindaRealcado = t.realce !== null && agora < t.realce.ateMs;
    return aindaRealcado || executandoTool(t, agora)
      ? t
      : { ...t, fimMs: agora, motivoFim: "tempo" };
  }

  if (logsAtivos) return { ...t, vistoLogAtivoMs: agora };

  if (t.vistoLogAtivoMs !== null) {
    // O log já esteve ativo e parou: espera a tolerância e conclui com o selo.
    return agora - t.vistoLogAtivoMs > GRACA_LOG_MS && !executandoTool(t, agora)
      ? { ...t, fimMs: agora, motivoFim: "log" }
      : t;
  }

  // Sem log que tenha estado ativo: vale o tempo depois da última tool.
  return !executandoTool(t, agora) && agora - t.ultimoEventoMs > SEM_LOG_MS
    ? { ...t, fimMs: agora, motivoFim: "tempo" }
    : t;
}

/** Estado visual do card agora, ou null quando não há o que mostrar. */
export function estadoVisivel(t: Tratativa, agora: number): EstadoAnimacaoCard | null {
  if (t.fimMs !== null) {
    if (t.motivoFim === "log" && agora - t.fimMs < SELO_CONCLUSAO_MS) {
      return { agente: t.agente, modo: "concluido", rotulo: rotuloAcaoCard(t.agente, "concluido") };
    }
    return null;
  }
  if (t.realce !== null && agora < t.realce.ateMs) {
    return { agente: t.agente, modo: t.realce.modo, rotulo: t.realce.rotulo };
  }
  return {
    agente: t.agente,
    modo: "trabalhando",
    rotulo: rotuloAcaoCard(t.agente, "trabalhando"),
  };
}

/** A tratativa já terminou e o selo (se houve) já passou: pode sair do mapa. */
export function tratativaExpirada(t: Tratativa, agora: number): boolean {
  if (t.fimMs === null) return false;
  if (t.motivoFim === "log") return agora - t.fimMs >= SELO_CONCLUSAO_MS;
  return true;
}

/**
 * Monta o mapa de estados visíveis. Só os `max` cards mais recentes em andamento recebem as
 * animações contínuas (`completa`); os outros ficam `leve`, só com a borda destacada.
 */
export function derivarEstados(
  tratativas: ReadonlyMap<string, Tratativa>,
  agora: number,
  max: number = MAX_ANIMACOES_COMPLETAS,
): Map<string, EstadoAnimacaoCard> {
  const itens: Array<{ id: string; t: Tratativa; estado: EstadoAnimacaoCard }> = [];
  for (const [id, t] of tratativas) {
    const estado = estadoVisivel(t, agora);
    if (estado) itens.push({ id, t, estado });
  }
  const andamento = itens
    .filter((i) => i.estado.modo !== "concluido")
    .sort((a, b) => b.t.ultimoEventoMs - a.t.ultimoEventoMs);
  const completas = new Set(andamento.slice(0, Math.max(0, max)).map((i) => i.id));

  const mapa = new Map<string, EstadoAnimacaoCard>();
  for (const { id, estado } of itens) {
    const intensidade = estado.modo === "concluido" || completas.has(id) ? "completa" : "leve";
    mapa.set(id, { ...estado, intensidade });
  }
  return mapa;
}

/** Texto curto que muda quando algo visível muda; evita renderizar à toa a cada tick. */
export function assinaturaEstados(estados: ReadonlyMap<string, EstadoAnimacaoCard>): string {
  return Array.from(estados, ([id, e]) => `${id}|${e.agente}|${e.modo}|${e.rotulo ?? ""}|${e.intensidade ?? ""}`)
    .sort()
    .join("\n");
}

/** Resume as atividades dos logs de um card: true se algum estiver ativo. */
export function algumLogAtivo(atividades: readonly AtividadeLog[]): boolean {
  return atividades.some((a) => a.situacao === "ativo");
}

/** Caminhos de log vinculados a cada card em tratativa sustentada e ainda não concluída. */
export function logsParaConsultar(
  tratativas: ReadonlyMap<string, Tratativa>,
  logsDoCard: (cardId: string) => readonly string[],
): Map<string, string[]> {
  const pedido = new Map<string, string[]>();
  for (const [id, t] of tratativas) {
    if (t.fimMs !== null || !t.sustentada) continue;
    const logs = logsDoCard(id);
    if (logs.length > 0) pedido.set(id, Array.from(new Set(logs)));
  }
  return pedido;
}

/** Distribui o resultado de uma consulta de logs entre os cards que a pediram. */
export function logsAtivosPorCard(
  pedido: ReadonlyMap<string, readonly string[]>,
  resultado: readonly AtividadeLog[],
): Map<string, boolean> {
  const ativos = new Set(resultado.filter((a) => a.situacao === "ativo").map((a) => a.nota));
  const saida = new Map<string, boolean>();
  for (const [id, logs] of pedido) {
    saida.set(id, logs.some((l) => ativos.has(l)));
  }
  return saida;
}

/** Duração dos efeitos pontuais do card (checklist marcado, comentário novo, chegada). */
export const DURACAO_EFEITO_CARD_MS = 2_000;
/** Duração da entrada de um comentário novo no painel do ticket. */
export const DURACAO_COMENTARIO_NOVO_MS = 3_000;

/** O que o card mostrava na renderização anterior, para detectar o que mudou. */
export interface SnapshotCard {
  feitos: number;
  comentarios: number;
  coluna: string;
}

/** Efeitos pontuais a tocar no card. */
export interface EfeitosCard {
  checklist: boolean;
  comentario: boolean;
  chegou: boolean;
}

export const EFEITOS_NENHUM: EfeitosCard = { checklist: false, comentario: false, chegou: false };

/** Compara dois retratos do card: item de checklist marcado, comentário novo ou coluna nova. */
export function detectarEfeitosCard(anterior: SnapshotCard, atual: SnapshotCard): EfeitosCard {
  return {
    checklist: atual.feitos > anterior.feitos,
    comentario: atual.comentarios > anterior.comentarios,
    chegou: atual.coluna !== anterior.coluna,
  };
}

/** Há algum efeito a tocar. */
export function temEfeito(e: EfeitosCard): boolean {
  return e.checklist || e.comentario || e.chegou;
}

/** Chaves que não estavam na lista anterior; sem lista anterior (primeira leitura), nenhuma. */
export function chavesNovas(anterior: ReadonlySet<string> | null, atuais: readonly string[]): string[] {
  if (anterior === null) return [];
  return atuais.filter((k) => !anterior.has(k));
}
