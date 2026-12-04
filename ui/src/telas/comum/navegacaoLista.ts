// Navegação por setas numa lista de itens focáveis (botões), para telas com listas longas.
import type { KeyboardEvent } from "react";

/**
 * Índice do item que recebe o foco depois de `tecla`, ou null quando a tecla não navega.
 * ↑ e ↓ andam um item (sem dar a volta); Home e End vão ao primeiro e ao último.
 */
export function proximoIndice(atual: number, total: number, tecla: string): number | null {
  if (total <= 0) return null;
  switch (tecla) {
    case "ArrowDown":
      return Math.min(atual + 1, total - 1);
    case "ArrowUp":
      return atual <= 0 ? 0 : atual - 1;
    case "Home":
      return 0;
    case "End":
      return total - 1;
    default:
      return null;
  }
}

/**
 * Trata ↑, ↓, Home e End num contêiner de itens que casam com `seletor`: move o foco entre
 * eles sem passar por campos de texto. Use no `onKeyDown` do contêiner. Devolve true se tratou a tecla.
 */
export function navegarPorSetas(evento: KeyboardEvent<HTMLElement>, seletor: string): boolean {
  const alvo = evento.target;
  if (!(alvo instanceof HTMLElement) || !alvo.matches(seletor)) return false;
  const itens = Array.from(evento.currentTarget.querySelectorAll<HTMLElement>(seletor)).filter(
    (item) => item.offsetParent !== null,
  );
  const destino = proximoIndice(itens.indexOf(alvo), itens.length, evento.key);
  if (destino === null) return false;
  evento.preventDefault();
  const proximo = itens[destino];
  proximo?.focus();
  proximo?.scrollIntoView({ block: "nearest" });
  return true;
}
