// Lógica pura da ordem dos ícones da barra de módulos (AIE-50).
// A ordem salva é uma lista de ids em sequência, vale para o app todo e pode
// estar defasada: ids que não existem mais são ignorados e módulos novos
// entram no fim, na ordem padrão.

/** Id do botão Notas, que não faz parte de MODULOS mas se reordena como os outros. */
export const ID_NOTAS = "notas";

/** Id do botão Busca com IA (AIE-61): abre o chat sobreposto, não é um módulo nem uma aba. */
export const ID_BUSCA_IA = "busca-ia";

/**
 * Aplica a ordem salva a um grupo de ids (na ordem padrão): primeiro os ids
 * salvos que pertencem ao grupo, na ordem salva, sem repetição; depois, no fim,
 * os ids do grupo que a ordem salva não conhece. Ids salvos desconhecidos são
 * ignorados.
 */
export function aplicarOrdem<T extends string>(padrao: readonly T[], salva: readonly string[]): T[] {
  const conhecidos = new Set<string>(padrao);
  const resultado: T[] = [];
  const usados = new Set<string>();
  for (const id of salva) {
    if (conhecidos.has(id) && !usados.has(id)) {
      usados.add(id);
      resultado.push(id as T);
    }
  }
  for (const id of padrao) {
    if (!usados.has(id)) resultado.push(id);
  }
  return resultado;
}

/**
 * Quando a ordem salva não conhece `novo` (módulo que chegou depois de a pessoa reordenar), põe
 * `novo` logo antes de `referencia` em vez do fim do grupo. Com `novo` na ordem salva, ou sem
 * `referencia` no grupo, devolve a lista igual.
 */
export function posicionarNovoAntes<T extends string>(
  lista: readonly T[],
  salva: readonly string[],
  novo: T,
  referencia: T,
): T[] {
  if (salva.length === 0 || salva.includes(novo) || !lista.includes(novo) || !lista.includes(referencia)) {
    return [...lista];
  }
  const sem = lista.filter((id) => id !== novo);
  const posicao = sem.indexOf(referencia);
  return [...sem.slice(0, posicao), novo, ...sem.slice(posicao)];
}

/**
 * Quando a ordem salva não conhece `novo`, põe `novo` logo depois de `referencia` em vez do fim do
 * grupo (AIE-61: a Busca com IA entra logo depois de Notas). Com `novo` na ordem salva, ordem
 * vazia ou sem `referencia` no grupo, devolve a lista igual.
 */
export function posicionarNovoDepois<T extends string>(
  lista: readonly T[],
  salva: readonly string[],
  novo: T,
  referencia: T,
): T[] {
  if (salva.length === 0 || salva.includes(novo) || !lista.includes(novo) || !lista.includes(referencia)) {
    return [...lista];
  }
  const sem = lista.filter((id) => id !== novo);
  const posicao = sem.indexOf(referencia) + 1;
  return [...sem.slice(0, posicao), novo, ...sem.slice(posicao)];
}

/** Move o item de `de` para a posição `para` (índices da lista original); fora do intervalo, devolve a lista igual. */
export function moverItem<T>(lista: readonly T[], de: number, para: number): T[] {
  const copia = [...lista];
  if (de < 0 || de >= copia.length || para < 0 || para >= copia.length || de === para) return copia;
  const [item] = copia.splice(de, 1);
  copia.splice(para, 0, item as T);
  return copia;
}

/** Junta a ordem dos grupos (topo e base) na lista única que vai para as configurações. */
export function ordemParaSalvar(...grupos: readonly (readonly string[])[]): string[] {
  return grupos.flatMap((grupo) => [...grupo]);
}

/** Indica se a ordem salva muda alguma coisa em relação ao padrão dos grupos. */
export function ordemPersonalizada(
  salva: readonly string[],
  ...gruposPadrao: readonly (readonly string[])[]
): boolean {
  return gruposPadrao.some((padrao) => aplicarOrdem(padrao, salva).some((id, i) => id !== padrao[i]));
}

/** Estado de um arraste em curso: de onde saiu, para onde vai e quanto o ponteiro andou. */
export interface DestinoArraste {
  /** Índice, no grupo, do item arrastado. */
  origem: number;
  /** Índice, no grupo, onde o item cairá se soltar agora. */
  destino: number;
}

/**
 * Calcula o índice de destino de um arraste vertical. `centros` são os centros
 * verticais originais dos itens do grupo (ordem de cima para baixo) e `centro`
 * é o centro atual do item arrastado. O destino é o item cujo centro está mais
 * perto, sempre dentro do grupo.
 */
export function destinoDoArraste(centros: readonly number[], centro: number): number {
  if (centros.length === 0) return 0;
  let melhor = 0;
  let menor = Number.POSITIVE_INFINITY;
  centros.forEach((c, i) => {
    const distancia = Math.abs(c - centro);
    if (distancia < menor) {
      menor = distancia;
      melhor = i;
    }
  });
  return melhor;
}

/**
 * Deslocamento vertical, em px, de cada item do grupo durante o arraste, para
 * abrir o espaço do destino: os itens entre origem e destino cedem um lugar.
 * O próprio item arrastado devolve 0 (ele segue o ponteiro).
 */
export function deslocamentosDoArraste(
  topos: readonly number[],
  origem: number,
  destino: number,
): number[] {
  return topos.map((_, i) => {
    if (i === origem) return 0;
    if (destino > origem && i > origem && i <= destino) return (topos[i - 1] ?? 0) - (topos[i] ?? 0);
    if (destino < origem && i >= destino && i < origem) return (topos[i + 1] ?? 0) - (topos[i] ?? 0);
    return 0;
  });
}
