// Lógica pura do widget de Foco e da bolinha: o que cada situação do timer mostra, o anel de
// progresso, os atalhos de teclado e a troca de tarefa. Sem DOM, React nem Tauri.
import type { ResumoAgora, SituacaoTimer } from "../telas/sticky-notes/focoLogica";
import type { TarefaFoco } from "../telas/sticky-notes/apiSticky";
import { horarioValido } from "../telas/sticky-notes/horario";
import { descreverRelogio, formatarMinutos, formatarRelogio, rotuloDuracao } from "../telas/sticky-notes/duracao";

/** Perímetro do anel em unidades (o círculo usa `pathLength="100"`). */
const PERIMETRO_ANEL = 100;

/** Quanto do anel fica escondido: 100 = vazio, 0 = cheio. Recebe o percentual de tempo já usado. */
export function deslocamentoAnel(percentualUsado: number): number {
  if (!Number.isFinite(percentualUsado)) return PERIMETRO_ANEL;
  const usado = Math.min(100, Math.max(0, percentualUsado));
  return Math.round((PERIMETRO_ANEL - usado) * 100) / 100;
}

/**
 * Estado visual da pílula da bolinha. `pausado`, `parado` (tem timer, ainda não iniciou) e
 * `sem-timer` usam o visual neutro (anel e glifo em `--text-muted`); `concluindo` é o instante da
 * conclusão (anel completo e o "pop" do check), antes de a pílula mostrar a próxima tarefa.
 */
export type EstadoPilula = "andamento" | "pausado" | "parado" | "sem-timer" | "esgotado" | "vazio" | "concluindo";

/** Glifo Lucide dentro do anel: Check, Pause, CircleAlert, Play ou Plus. */
export type GlifoPilula = "check" | "pause" | "alerta" | "play" | "mais";

export interface VisaoPilula {
  estado: EstadoPilula;
  glifo: GlifoPilula;
  /** Tempo compacto no centro da bolinha quando há timer definido ("1h 30m", "45m", "1h", "<1m"); `null` mostra o glifo. */
  tempoCentro: string | null;
  /** Linha forte: o nome da tarefa atual ("Adicionar" sem tarefa); a interface trunca com reticências. */
  titulo: string;
  /** Linha discreta: o tempo ou o estado ("38 min", "<1 min", "Pausado", "Esgotou", "Sem timer", "Concluída"; "nova tarefa" sem tarefa). */
  subtitulo: string;
  /** Quanto do anel está preenchido, de 0 a 1 (tempo gasto); `null` não desenha o anel (sem tarefa). */
  fracao: number | null;
  /** O timer está rodando e falta menos de 1 minuto (o título pulsa de leve uma vez por minuto). */
  urgente: boolean;
  /** Nome acessível do botão. */
  rotulo: string;
  /** Dica do mouse. */
  dica: string;
}

const SUFIXO_ABRIR = "Passe o mouse ou pressione Tab para abrir o card";
/** Tempo que a pílula fica no estado `concluindo` antes de mostrar a próxima tarefa. */
export const CONCLUSAO_PILULA_MS = 700;

function minutosCheios(segundos: number): number {
  return Math.max(0, Math.floor(segundos / 60));
}

/** Tempo restante compacto no centro da bolinha quando há timer definido: "1h 30m", "45m", "1h", "<1m". */
export function formatarTempoBolinha(restanteSeg: number): string {
  const totalMin = minutosCheios(restanteSeg);
  if (totalMin < 1) return "<1m";
  if (totalMin < 60) return `${totalMin}m`;
  const horas = Math.floor(totalMin / 60);
  const minutos = totalMin % 60;
  return minutos === 0 ? `${horas}h` : `${horas}h ${minutos}m`;
}

/** Título da pílula com timer rodando: "38 min", ou "<1 min" quando falta menos de um minuto. */
function tituloMinutos(restanteSeg: number): string {
  const m = minutosCheios(restanteSeg);
  return m < 1 ? "<1 min" : `${m} min`;
}

/** Minutos restantes para falar: "1 minuto", "38 minutos", "menos de 1 minuto". */
function falaMinutos(restanteSeg: number): string {
  const m = minutosCheios(restanteSeg);
  if (m < 1) return "menos de 1 minuto";
  return `${m} ${m === 1 ? "minuto" : "minutos"}`;
}

function fracaoDoAnel(percentual: number): number {
  if (!Number.isFinite(percentual)) return 0;
  return Math.round(Math.min(100, Math.max(0, percentual))) / 100;
}

/** Visual da pílula para a situação do timer (função pura: título, subtítulo, glifo, anel e estado). */
export function visaoPilula(agora: ResumoAgora): VisaoPilula {
  const nome = agora.tarefa?.titulo ?? "";
  switch (agora.situacao) {
    case "sem-tarefa":
      return {
        estado: "vazio",
        glifo: "mais",
        tempoCentro: null,
        titulo: "Adicionar",
        subtitulo: "nova tarefa",
        fracao: null,
        urgente: false,
        rotulo: "Foco: sem tarefa. Passe o mouse ou pressione Tab para adicionar uma",
        dica: "Sem tarefa · adicionar a próxima",
      };
    case "esgotado":
      return {
        estado: "esgotado",
        glifo: "alerta",
        tempoCentro: null,
        titulo: nome,
        subtitulo: "Esgotou",
        fracao: 1,
        urgente: false,
        rotulo: `Foco: ${nome}, tempo esgotado. ${SUFIXO_ABRIR}`,
        dica: "Tempo esgotado · arraste para mover",
      };
    case "rodando": {
      const min = minutosCheios(agora.restanteSeg);
      return {
        estado: "andamento",
        glifo: "check",
        tempoCentro: formatarTempoBolinha(agora.restanteSeg),
        titulo: nome,
        subtitulo: tituloMinutos(agora.restanteSeg),
        fracao: fracaoDoAnel(agora.percentual),
        urgente: agora.restanteSeg < 60,
        rotulo: `Foco: ${nome}, ${falaMinutos(agora.restanteSeg)} restantes. ${SUFIXO_ABRIR}`,
        dica: `Foco · ${min < 1 ? "menos de 1 min" : `${min} min`} restantes · arraste para mover`,
      };
    }
    case "pausado":
      return {
        estado: "pausado",
        glifo: "pause",
        tempoCentro: formatarTempoBolinha(agora.restanteSeg),
        titulo: nome,
        subtitulo: "Pausado",
        fracao: fracaoDoAnel(agora.percentual),
        urgente: false,
        rotulo: `Foco pausado: ${nome}, ${falaMinutos(agora.restanteSeg)} restantes. ${SUFIXO_ABRIR}`,
        dica: "Foco pausado · arraste para mover",
      };
    case "parado": {
      const minutos = Math.max(1, Math.round(agora.duracaoSeg / 60));
      return {
        estado: "parado",
        glifo: "play",
        tempoCentro: formatarTempoBolinha(agora.duracaoSeg),
        titulo: nome,
        subtitulo: `${minutos} min`,
        fracao: 0,
        urgente: false,
        rotulo: `Foco: ${nome}, pronta para iniciar. ${SUFIXO_ABRIR}`,
        dica: "Foco · pronta para iniciar · arraste para mover",
      };
    }
    default:
      return {
        estado: "sem-timer",
        glifo: "check",
        tempoCentro: null,
        titulo: nome,
        subtitulo: "Sem timer",
        fracao: 0,
        urgente: false,
        rotulo: `Foco: ${nome}, sem timer. ${SUFIXO_ABRIR}`,
        dica: "Foco · sem timer · arraste para mover",
      };
  }
}

/** A pílula no instante da conclusão de `nome`: anel completo e o check dando o "pop". */
export function visaoPilulaConcluida(nome: string): VisaoPilula {
  return {
    estado: "concluindo",
    glifo: "check",
    tempoCentro: null,
    titulo: nome,
    subtitulo: "Concluída",
    fracao: 1,
    urgente: false,
    rotulo: `Foco: ${nome}, concluída`,
    dica: "Tarefa concluída",
  };
}

/** Textos do bloco do timer no card. */
export interface TextosTimer {
  /** Relógio: "38:12" ou "+00:04" no tempo esgotado. */
  tempo: string;
  /** Descrição falada do relógio. */
  ariaTempo: string;
  /** Selo do estado ("Rodando", "Pausado", "Pronta para iniciar", "Tempo esgotado · 1h"). */
  estado: string;
  /** Linha pequena abaixo do selo ("de 1h", "tempo extra"). */
  detalhe: string;
}

/** Textos do timer para uma tarefa com duração; `null` quando não há timer para mostrar. */
export function textosTimer(agora: ResumoAgora): TextosTimer | null {
  const total = formatarMinutos(agora.duracaoSeg / 60);
  switch (agora.situacao) {
    case "rodando":
      return {
        tempo: formatarRelogio(agora.restanteSeg),
        ariaTempo: descreverRelogio(agora.restanteSeg),
        estado: "Rodando",
        detalhe: `de ${total}`,
      };
    case "pausado":
      return {
        tempo: formatarRelogio(agora.restanteSeg),
        ariaTempo: `${descreverRelogio(agora.restanteSeg)}, pausado`,
        estado: "Pausado",
        detalhe: `de ${total}`,
      };
    case "parado":
      return {
        tempo: formatarRelogio(agora.duracaoSeg),
        ariaTempo: `${total}, pronta para iniciar`,
        estado: "Pronta para iniciar",
        detalhe: `de ${total}`,
      };
    case "esgotado":
      return {
        tempo: formatarRelogio(agora.restanteSeg),
        ariaTempo: descreverRelogio(agora.restanteSeg),
        estado: `Tempo esgotado · ${total}`,
        detalhe: "tempo extra",
      };
    default:
      return null;
  }
}

/** Quais controles o card mostra em cada situação. */
export interface ControlesTimer {
  principal: "pausar" | "iniciar" | "concluir";
  /** Mostra Reiniciar (desabilitado enquanto não há timer iniciado). */
  reiniciar: "oculto" | "desabilitado" | "ativo";
  estender: boolean;
}

export function controlesTimer(situacao: SituacaoTimer): ControlesTimer | null {
  switch (situacao) {
    case "rodando":
      return { principal: "pausar", reiniciar: "ativo", estender: true };
    case "pausado":
      return { principal: "iniciar", reiniciar: "ativo", estender: true };
    case "parado":
      return { principal: "iniciar", reiniciar: "desabilitado", estender: true };
    case "esgotado":
      return { principal: "concluir", reiniciar: "oculto", estender: true };
    default:
      return null;
  }
}

/** Linha "Próxima": nome e duração da segunda pendente, ou `null` quando é a última. */
export function proximaTarefa(
  pendentes: readonly TarefaFoco[],
): { nome: string; duracao: string; horario: string | null } | null {
  const proxima = pendentes[1];
  if (proxima === undefined) return null;
  return { nome: proxima.titulo, duracao: rotuloDuracao(proxima.duracao_min), horario: horarioValido(proxima.horario) };
}

/** Ação de teclado do widget. */
export type AcaoAtalho = "alternar" | "concluir" | "reiniciar" | "mais5" | "mais15" | "fila" | "bolinha" | "esc";

export interface TeclaPressionada {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

/**
 * Atalho do widget: Espaço pausa/inicia, Ctrl+Enter conclui, Ctrl+R reinicia, Ctrl+5 e Ctrl+1 somam
 * 5 e 15 min, Ctrl+L abre/recolhe a fila, Ctrl+Shift+F reduz/expande, Esc recolhe.
 * Dentro de um campo de texto ou botão só valem Ctrl+L, Ctrl+Shift+F e Esc.
 */
export function acaoDoAtalho(tecla: TeclaPressionada, emControle: boolean): AcaoAtalho | null {
  if (tecla.altKey || tecla.metaKey) return null;
  const k = tecla.key.toLowerCase();
  if (tecla.key === "Escape") return "esc";
  if (tecla.ctrlKey && tecla.shiftKey) return k === "f" ? "bolinha" : null;
  if (tecla.ctrlKey) {
    if (k === "l") return "fila";
    if (emControle) return null;
    if (tecla.key === "Enter") return "concluir";
    if (k === "r") return "reiniciar";
    if (k === "5") return "mais5";
    if (k === "1") return "mais15";
    return null;
  }
  if (tecla.key === " " && !tecla.shiftKey && !emControle) return "alternar";
  return null;
}

/** A tarefa que acabou de sair do topo da fila, para a transição suave da troca. */
export interface TrocaTarefa {
  titulo: string;
  /** Foi concluída (risco e caixa marcada) em vez de pulada ou removida. */
  concluida: boolean;
}

export function decidirTroca(
  anterior: string | null,
  atual: string | null,
  ultimaConcluida: string | null,
): TrocaTarefa | null {
  if (anterior === null || anterior === atual) return null;
  return { titulo: anterior, concluida: ultimaConcluida === anterior };
}

/**
 * Título da tarefa que a pílula mostra como "concluída" (anel completo e pop do check) antes de
 * trocar para a próxima: só quando a tarefa que saiu do topo foi concluída, e não pulada ou removida.
 */
export function decidirConclusaoPilula(
  anterior: string | null,
  atual: string | null,
  ultimaConcluida: string | null,
): string | null {
  const troca = decidirTroca(anterior, atual, ultimaConcluida);
  return troca !== null && troca.concluida ? troca.titulo : null;
}

/** Texto do aviso depois de concluir: "Concluída em 41 min". */
export function textoConclusao(gastoMin: number): string {
  return `Concluída em ${formatarMinutos(gastoMin)}`;
}

/** O que o Espaço faz: pausa o timer rodando ou inicia o parado ou pausado; no resto, nada. */
export function decidirAlternar(situacao: SituacaoTimer): "pausar" | "iniciar" | null {
  if (situacao === "rodando") return "pausar";
  if (situacao === "pausado" || situacao === "parado") return "iniciar";
  return null;
}

/** Distância, em px, a partir da qual apertar e mover a bolinha vira arraste da janela (e não clique). */
export const LIMIAR_ARRASTE_PX = 4;

export function passouDoLimiarArraste(
  inicio: { x: number; y: number },
  atual: { x: number; y: number },
  limiar: number = LIMIAR_ARRASTE_PX,
): boolean {
  return Math.hypot(atual.x - inicio.x, atual.y - inicio.y) > limiar;
}

/**
 * Índices na lista completa de pendentes para "Pular para esta": a tarefa da posição `i` em
 * `pendentes.slice(1)` (índice `i + 1`) passa a ser a tarefa atual (índice `0`).
 */
export function indicesPularPara(posicaoNasSeguintes: number): { de: number; para: number } {
  return { de: posicaoNasSeguintes + 1, para: 0 };
}
