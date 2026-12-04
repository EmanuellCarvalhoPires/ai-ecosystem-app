// Duração das tarefas do Foco: leitura do que o usuário digita ("1h30", "50 min")
// e formatação do relógio e dos rótulos. Funções puras, sem DOM nem Tauri.

/** Maior duração aceita: 24 horas. */
export const DURACAO_MAXIMA_MIN = 24 * 60;

/** Atalhos de duração do formulário (em minutos). */
export const DURACOES_RAPIDAS: readonly number[] = [15, 30, 45, 60];

export type ResultadoDuracao = { ok: true; minutos: number } | { ok: false; motivo: string };

function resultado(minutos: number): ResultadoDuracao {
  if (!Number.isFinite(minutos) || minutos <= 0) {
    return { ok: false, motivo: "A duração precisa ser maior que zero." };
  }
  const arredondado = Math.round(minutos);
  if (arredondado < 1) return { ok: false, motivo: "A duração precisa ser de pelo menos 1 minuto." };
  if (arredondado > DURACAO_MAXIMA_MIN) return { ok: false, motivo: "Use no máximo 24 horas." };
  return { ok: true, minutos: arredondado };
}

const MOTIVO_FORMATO = 'Não entendi a duração. Use algo como "45", "50 min", "1h" ou "1h30".';

/**
 * Lê uma duração digitada: "45" (minutos), "50 min", "1h", "1h30", "1h 30 min",
 * "1,5h", "1:30" e "90m". Devolve os minutos ou o motivo do erro.
 */
export function interpretarDuracao(texto: string): ResultadoDuracao {
  const t = texto.trim().toLowerCase().replace(/\s+/g, " ");
  if (t === "") return { ok: false, motivo: "Digite uma duração." };

  let m = /^(\d+)$/.exec(t);
  if (m) return resultado(Number(m[1]));

  m = /^(\d+) ?(?:m|min|mins|minuto|minutos)$/.exec(t);
  if (m) return resultado(Number(m[1]));

  m = /^(\d+) ?(?:h|hr|hrs|hora|horas)$/.exec(t);
  if (m) return resultado(Number(m[1]) * 60);

  m = /^(\d+) ?(?:h|hr|hrs|hora|horas) ?(\d+)(?: ?(?:m|min|mins|minuto|minutos))?$/.exec(t);
  if (m) {
    const minutos = Number(m[2]);
    if (minutos >= 60) return { ok: false, motivo: "Depois das horas, use até 59 minutos." };
    return resultado(Number(m[1]) * 60 + minutos);
  }

  m = /^(\d+)[.,](\d+) ?(?:h|hr|hrs|hora|horas)$/.exec(t);
  if (m) return resultado(Number(`${m[1]}.${m[2]}`) * 60);

  m = /^(\d+):(\d{1,2})$/.exec(t);
  if (m) {
    const minutos = Number(m[2]);
    if (minutos >= 60) return { ok: false, motivo: "Depois dos dois pontos, use até 59 minutos." };
    return resultado(Number(m[1]) * 60 + minutos);
  }

  return { ok: false, motivo: MOTIVO_FORMATO };
}

/** Formata minutos para leitura: "15 min", "1h", "1h30". */
export function formatarMinutos(minutos: number): string {
  const total = Math.max(0, Math.round(minutos));
  if (total < 60) return `${total} min`;
  const horas = Math.floor(total / 60);
  const resto = total % 60;
  return resto === 0 ? `${horas}h` : `${horas}h${String(resto).padStart(2, "0")}`;
}

/** Rótulo da duração de uma tarefa; sem duração, "Sem timer". */
export function rotuloDuracao(minutos: number | null | undefined): string {
  return minutos === null || minutos === undefined ? "Sem timer" : formatarMinutos(minutos);
}

/** Texto do campo de edição para uma duração em minutos ("" quando não há). */
export function textoDeDuracao(minutos: number | null | undefined): string {
  return minutos === null || minutos === undefined ? "" : formatarMinutos(minutos);
}

function doisDigitos(n: number): string {
  return String(n).padStart(2, "0");
}

/**
 * Relógio do timer: "38:12" com tempo sobrando; "+01:05" quando o tempo esgotou.
 * Os minutos não passam para horas (60 minutos aparecem como "60:00").
 */
export function formatarRelogio(restanteSeg: number): string {
  const inteiro = Math.round(restanteSeg);
  const absoluto = Math.abs(inteiro);
  const texto = `${doisDigitos(Math.floor(absoluto / 60))}:${doisDigitos(absoluto % 60)}`;
  return inteiro < 0 ? `+${texto}` : texto;
}

/** Descrição falada do relógio, para leitores de tela. */
export function descreverRelogio(restanteSeg: number): string {
  const inteiro = Math.round(restanteSeg);
  const absoluto = Math.abs(inteiro);
  const minutos = Math.floor(absoluto / 60);
  const segundos = absoluto % 60;
  const partes = `${minutos} ${minutos === 1 ? "minuto" : "minutos"} e ${segundos} ${segundos === 1 ? "segundo" : "segundos"}`;
  return inteiro < 0 ? `Tempo esgotado há ${partes}` : `${partes} restantes`;
}

/** Percentual do tempo já usado (0 a 100); sem duração, 0. */
export function percentualUsado(duracaoSeg: number, restanteSeg: number): number {
  if (!(duracaoSeg > 0)) return 0;
  const usado = ((duracaoSeg - restanteSeg) / duracaoSeg) * 100;
  return Math.min(100, Math.max(0, Math.round(usado)));
}

/** Soma de minutos das tarefas concluídas, para "36 min no total". */
export function totalGastoMin(concluidas: readonly { gasto_min: number }[]): number {
  return concluidas.reduce((soma, t) => soma + Math.max(0, t.gasto_min), 0);
}

/** Troca {tarefa} e {duracao} no texto da notificação (prévia e envio usam a mesma regra). */
export function aplicarTextoNotificacao(modelo: string, tarefa: string, duracaoMin: number | null): string {
  return modelo.split("{tarefa}").join(tarefa).split("{duracao}").join(rotuloDuracao(duracaoMin));
}
