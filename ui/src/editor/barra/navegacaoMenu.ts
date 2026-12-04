/*
 * Navegação por teclado dentro de um menu (funções puras, sem DOM).
 * Os índices são posições na lista de itens; -1 significa "nenhum item focado".
 */

/** Teclas de movimento tratadas pelo menu. */
export type TeclaMenu = "ArrowDown" | "ArrowUp" | "Home" | "End";

/**
 * Próximo índice focado, pulando itens desabilitados. As setas andam
 * circularmente; Home e End vão ao primeiro e ao último item habilitado.
 * Devolve -1 se a lista é vazia ou se todos os itens estão desabilitados.
 */
export function proximoIndice(
  atual: number,
  total: number,
  tecla: TeclaMenu,
  desabilitados: ReadonlySet<number>,
): number {
  if (total <= 0) return -1;
  const habilitado = (indice: number) => !desabilitados.has(indice);

  if (tecla === "Home") {
    for (let i = 0; i < total; i++) if (habilitado(i)) return i;
    return -1;
  }
  if (tecla === "End") {
    for (let i = total - 1; i >= 0; i--) if (habilitado(i)) return i;
    return -1;
  }

  const passo = tecla === "ArrowDown" ? 1 : -1;
  // Sem foco: ArrowDown começa antes do primeiro, ArrowUp antes do último.
  let indice = atual >= 0 && atual < total ? atual : passo === 1 ? -1 : total;
  for (let tentativas = 0; tentativas < total; tentativas++) {
    indice = (((indice + passo) % total) + total) % total;
    if (habilitado(indice)) return indice;
  }
  return -1;
}

/**
 * Type-ahead: índice do próximo item (depois de `atual`, circularmente) cujo
 * rótulo começa com a letra, sem diferenciar maiúsculas. Devolve -1 se nenhum
 * casa ou se `letra` não é um único caractere.
 */
export function indicePorInicial(itens: string[], letra: string, atual: number): number {
  if (itens.length === 0 || letra.length !== 1) return -1;
  const alvo = letra.toLowerCase();
  const total = itens.length;
  const inicio = atual >= 0 && atual < total ? atual : -1;
  for (let passo = 1; passo <= total; passo++) {
    const indice = (((inicio + passo) % total) + total) % total;
    if (itens[indice].toLowerCase().startsWith(alvo)) return indice;
  }
  return -1;
}
