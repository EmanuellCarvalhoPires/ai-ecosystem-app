// Lógica pura da Fila de Foco no front: situação do cartão Agora, duração do
// formulário, reordenação e textos de contagem. Sem DOM nem Tauri.
import { percentualUsado, interpretarDuracao } from "./duracao";
import { horarioDoCampo } from "./horario";
import { restanteSeg, type EstadoFoco, type TarefaFoco } from "./apiSticky";

/** Situação do timer da tarefa atual. */
export type SituacaoTimer = "sem-tarefa" | "sem-timer" | "parado" | "rodando" | "pausado" | "esgotado";

export interface ResumoAgora {
  situacao: SituacaoTimer;
  tarefa: TarefaFoco | null;
  /** Duração total em segundos (0 sem timer). */
  duracaoSeg: number;
  /** Segundos restantes; negativo quando esgotou. */
  restanteSeg: number;
  /** Percentual do tempo já usado (0 a 100). */
  percentual: number;
}

/**
 * Resumo da tarefa atual (a primeira pendente) para o cartão Agora e o widget.
 * O timer só vale se for da mesma tarefa; um timer de outra tarefa é ignorado.
 */
export function resumoAgora(estado: EstadoFoco | null, agoraMs: number): ResumoAgora {
  const tarefa = estado?.fila.pendentes[0] ?? null;
  if (estado === null || tarefa === null) {
    return { situacao: "sem-tarefa", tarefa: null, duracaoSeg: 0, restanteSeg: 0, percentual: 0 };
  }
  const timer = estado.timer;
  if (timer === null || timer.titulo !== tarefa.titulo) {
    const duracaoSeg = (tarefa.duracao_min ?? 0) * 60;
    return {
      situacao: tarefa.duracao_min === null ? "sem-timer" : "parado",
      tarefa,
      duracaoSeg,
      restanteSeg: duracaoSeg,
      percentual: 0,
    };
  }
  const restante = restanteSeg(timer, agoraMs);
  const situacao: SituacaoTimer = restante < 0 ? "esgotado" : timer.iniciado_em_ms === null ? "pausado" : "rodando";
  return {
    situacao,
    tarefa,
    duracaoSeg: timer.duracao_seg,
    restanteSeg: restante,
    percentual: percentualUsado(timer.duracao_seg, restante),
  };
}

/** Rótulo curto da situação do timer, para o selo do cartão. */
export function rotuloSituacao(situacao: SituacaoTimer): string {
  switch (situacao) {
    case "rodando":
      return "Rodando";
    case "pausado":
      return "Pausado";
    case "esgotado":
      return "Tempo esgotado";
    case "parado":
      return "Parado";
    case "sem-timer":
      return "Sem timer";
    default:
      return "";
  }
}

/** Escolha de duração do formulário: minutos de um atalho ou `null` para "Sem timer". */
export type EscolhaDuracao = number | null;

export type DuracaoDoFormulario = { ok: true; minutos: number | null } | { ok: false; motivo: string };

/**
 * Duração final da tarefa nova: o texto digitado em "Outra duração" vale mais que o
 * atalho escolhido; vazio, vale o atalho.
 */
export function duracaoDoFormulario(escolha: EscolhaDuracao, manual: string): DuracaoDoFormulario {
  if (manual.trim() === "") return { ok: true, minutos: escolha };
  const lida = interpretarDuracao(manual);
  return lida.ok ? { ok: true, minutos: lida.minutos } : { ok: false, motivo: lida.motivo };
}

/** Valor da edição inline: campo vazio é "Sem timer". */
export function duracaoDaEdicao(texto: string): DuracaoDoFormulario {
  if (texto.trim() === "") return { ok: true, minutos: null };
  const lida = interpretarDuracao(texto);
  return lida.ok ? { ok: true, minutos: lida.minutos } : { ok: false, motivo: lida.motivo };
}

/** Horário do formulário e da edição: campo vazio é "sem horário"; inválido é erro de campo. */
export type HorarioDoFormulario = { ok: true; horario: string | null } | { ok: false; motivo: string };

export function horarioDoFormulario(texto: string): HorarioDoFormulario {
  return horarioDoCampo(texto);
}

/** Aviso do backend de que o horário de uma tarefa chegou. */
export interface DestaqueHorario {
  titulo: string;
  /** Posição na lista de pendentes quando o aviso foi emitido. */
  indice: number;
  /** Identifica o aviso, para o apagar só se ainda for o mesmo. */
  marca: number;
}

/**
 * Posição, entre as pendentes, da tarefa a destacar. Vale o índice do aviso se o título ainda bater;
 * se a fila mudou nesse meio tempo, vale a primeira pendente com o mesmo título; senão, nenhuma.
 */
export function indiceDestacado(
  pendentes: readonly { titulo: string }[],
  destaque: Pick<DestaqueHorario, "titulo" | "indice"> | null,
): number | null {
  if (destaque === null) return null;
  if (pendentes[destaque.indice]?.titulo === destaque.titulo) return destaque.indice;
  const achado = pendentes.findIndex((t) => t.titulo === destaque.titulo);
  return achado < 0 ? null : achado;
}

/** Limita um índice ao intervalo da lista. */
export function limitarIndice(indice: number, total: number): number {
  if (total <= 0) return 0;
  return Math.min(Math.max(indice, 0), total - 1);
}

/** Move um item de uma posição para outra (devolve uma lista nova). */
export function moverNaLista<T>(lista: readonly T[], de: number, para: number): T[] {
  const copia = [...lista];
  if (de < 0 || de >= copia.length) return copia;
  const destino = limitarIndice(para, copia.length);
  const [item] = copia.splice(de, 1);
  copia.splice(destino, 0, item);
  return copia;
}

/** Destino de um movimento por teclado (Alt+seta); `null` quando já está na ponta. */
export function destinoPorTeclado(indice: number, total: number, tecla: string): number | null {
  if (tecla === "ArrowUp") return indice > 0 ? indice - 1 : null;
  if (tecla === "ArrowDown") return indice < total - 1 ? indice + 1 : null;
  return null;
}

/**
 * Posição de soltura de um arraste: índice da linha sobre a qual o ponteiro está.
 * `centros` são os centros verticais das linhas, em ordem.
 */
export function indiceDeSoltura(centros: readonly number[], y: number): number {
  if (centros.length === 0) return 0;
  let indice = 0;
  for (let i = 0; i < centros.length; i++) {
    if (y > centros[i]) indice = i;
  }
  return indice;
}

/** "4 pendentes", "1 pendente", "Nenhuma pendente". */
export function textoPendentes(n: number): string {
  if (n === 0) return "0 pendentes";
  return `${n} ${n === 1 ? "pendente" : "pendentes"}`;
}

/** "2 concluídas hoje", "1 concluída hoje", "nenhuma concluída hoje". */
export function textoConcluidasHoje(n: number): string {
  if (n === 0) return "nenhuma concluída hoje";
  return `${n} ${n === 1 ? "concluída" : "concluídas"} hoje`;
}

/** Hora "09:41" de uma tarefa concluída (ISO); inválido devolve "". */
export function horaConclusao(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** A tarefa concluída é de hoje (dia local de `agoraMs`). */
export function ehDeHoje(iso: string, agoraMs: number): boolean {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return false;
  const a = new Date(agoraMs);
  return d.getFullYear() === a.getFullYear() && d.getMonth() === a.getMonth() && d.getDate() === a.getDate();
}
