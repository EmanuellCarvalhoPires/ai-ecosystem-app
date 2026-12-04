// Horário opcional das tarefas do Foco: leitura do que o usuário digita ("15:30", "15h30", "9h")
// e normalização para `HH:MM` (24 h, relógio local). Funções puras, sem DOM nem Tauri.

export type ResultadoHorario = { ok: true; horario: string } | { ok: false; motivo: string };

/** Resultado do campo opcional: vazio vale "sem horário" (`null`). */
export type HorarioDoCampo = { ok: true; horario: string | null } | { ok: false; motivo: string };

const MOTIVO_FORMATO = 'Não entendi o horário. Use algo como "15:30", "15h30" ou "9h".';

function doisDigitos(n: number): string {
  return String(n).padStart(2, "0");
}

function montar(hora: number, minuto: number): ResultadoHorario {
  if (hora > 23) return { ok: false, motivo: "A hora vai de 0 a 23." };
  if (minuto > 59) return { ok: false, motivo: "Os minutos vão de 00 a 59." };
  return { ok: true, horario: `${doisDigitos(hora)}:${doisDigitos(minuto)}` };
}

/**
 * Lê um horário digitado e devolve `HH:MM`: "15:30", "15h30", "15h", "9:05", "9h05", "15:30h".
 * Número solto ("15") é ambíguo e não vale. Texto vazio também é erro aqui: para o campo
 * opcional use `horarioDoCampo`.
 */
export function interpretarHorario(texto: string): ResultadoHorario {
  const t = texto.trim().toLowerCase().replace(/\s+/g, "");
  if (t === "") return { ok: false, motivo: "Digite um horário." };

  let m = /^(\d{1,2})h$/.exec(t);
  if (m) return montar(Number(m[1]), 0);

  m = /^(\d{1,2})[:h](\d{2})(?:h|min)?$/.exec(t);
  if (m) return montar(Number(m[1]), Number(m[2]));

  return { ok: false, motivo: MOTIVO_FORMATO };
}

/** Campo opcional do formulário e da edição: vazio é "sem horário"; inválido é erro de campo. */
export function horarioDoCampo(texto: string): HorarioDoCampo {
  if (texto.trim() === "") return { ok: true, horario: null };
  const lido = interpretarHorario(texto);
  return lido.ok ? { ok: true, horario: lido.horario } : { ok: false, motivo: lido.motivo };
}

/** Horário vindo do backend só vale se estiver em `HH:MM` (24 h); qualquer outra coisa vira `null`. */
export function horarioValido(horario: string | null | undefined): string | null {
  if (horario === null || horario === undefined) return null;
  const lido = /^(\d{2}):(\d{2})$/.exec(horario.trim());
  if (lido === null) return null;
  const r = montar(Number(lido[1]), Number(lido[2]));
  return r.ok ? r.horario : null;
}

/** Texto do campo de edição para um horário ("" quando não há). */
export function textoDeHorario(horario: string | null | undefined): string {
  return horarioValido(horario) ?? "";
}

/** Rótulo do horário de uma tarefa; sem horário, "Sem horário". */
export function rotuloHorario(horario: string | null | undefined): string {
  return horarioValido(horario) ?? "Sem horário";
}

/** Descrição falada, para leitores de tela: "às 15:30". */
export function descreverHorario(horario: string): string {
  return `às ${horario}`;
}
