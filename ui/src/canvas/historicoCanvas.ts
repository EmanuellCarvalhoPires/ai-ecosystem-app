// Histórico de desfazer e refazer, puro e imutável. Cada estado registrado é um
// passo; arrastos entram como um passo só porque o componente registra ao soltar.

export interface Historico<T> {
  passado: T[];
  presente: T;
  futuro: T[];
}

/** Quantos passos o passado guarda, no máximo. */
export const LIMITE_HISTORICO = 100;

export function iniciarHistorico<T>(estado: T): Historico<T> {
  return { passado: [], presente: estado, futuro: [] };
}

/** Novo passo: o presente vai para o passado e o futuro é apagado. */
export function registrar<T>(h: Historico<T>, novo: T): Historico<T> {
  const passado = [...h.passado, h.presente];
  if (passado.length > LIMITE_HISTORICO) passado.splice(0, passado.length - LIMITE_HISTORICO);
  return { passado, presente: novo, futuro: [] };
}

export function podeDesfazer<T>(h: Historico<T>): boolean {
  return h.passado.length > 0;
}

export function podeRefazer<T>(h: Historico<T>): boolean {
  return h.futuro.length > 0;
}

/** Volta um passo; sem passado, devolve o mesmo histórico. */
export function desfazer<T>(h: Historico<T>): Historico<T> {
  if (h.passado.length === 0) return h;
  const anterior = h.passado[h.passado.length - 1];
  return {
    passado: h.passado.slice(0, -1),
    presente: anterior,
    futuro: [h.presente, ...h.futuro],
  };
}

/** Avança um passo desfeito; sem futuro, devolve o mesmo histórico. */
export function refazer<T>(h: Historico<T>): Historico<T> {
  if (h.futuro.length === 0) return h;
  const [proximo, ...resto] = h.futuro;
  return { passado: [...h.passado, h.presente], presente: proximo, futuro: resto };
}
