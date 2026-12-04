// Lógica pura do foco e dos atalhos dos modais (testável sem DOM).

/** Seletor dos elementos que recebem foco pelo teclado dentro de um modal. */
export const SELETOR_FOCAVEL = [
  "a[href]",
  "button:not([disabled])",
  "input:not([disabled]):not([type='hidden'])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  "summary",
  "[tabindex]:not([tabindex='-1'])",
].join(",");

/** Índice do próximo elemento focável ao apertar Tab (ou Shift+Tab), em ciclo. */
export function proximoFoco(total: number, atual: number, voltar: boolean): number {
  if (total <= 0) return -1;
  if (atual < 0 || atual >= total) return voltar ? total - 1 : 0;
  return voltar ? (atual - 1 + total) % total : (atual + 1) % total;
}

/**
 * Para onde forçar o foco ao apertar Tab, ou `null` para deixar o navegador seguir a ordem natural.
 * Só interfere nos extremos (último + Tab, primeiro + Shift+Tab) e quando o foco está fora do modal.
 */
export function destinoDoTab(total: number, atual: number, voltar: boolean): number | null {
  if (total <= 0) return -1;
  if (atual < 0 || atual >= total) return voltar ? total - 1 : 0;
  if (voltar && atual === 0) return total - 1;
  if (!voltar && atual === total - 1) return 0;
  return null;
}

/** Parte do evento de teclado que importa para os atalhos globais. */
export interface TeclaPressionada {
  key: string;
  ctrlKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}

/**
 * Atalhos da casca (Ctrl+Tab, Ctrl+W, Ctrl+N, Ctrl+O, Ctrl+P, Ctrl+Shift+F, Ctrl+Shift+T) que não podem agir por trás de um modal aberto.
 * As janelas de busca (Ctrl+O e Ctrl+P) passam `permitirPaletas` para poder trocar uma pela outra.
 */
export function atalhoGlobalBloqueado(tecla: TeclaPressionada, permitirPaletas: boolean): boolean {
  if (!tecla.ctrlKey || tecla.altKey || tecla.metaKey) return false;
  const letra = tecla.key.toLowerCase();
  if (tecla.key === "Tab") return true;
  if (tecla.shiftKey) return letra === "f" || letra === "t";
  if (letra === "w" || letra === "n") return true;
  if (letra === "o" || letra === "p") return !permitirPaletas;
  return false;
}
