// Lógica pura da lista de favoritos: alternar, reordenar e consultar.
import type { Favorito } from "./apiNavegacao";

/** Tira o favorito se já existe; senão acrescenta no fim. */
export function alternarFavorito(
  lista: Favorito[],
  caminho: string,
  titulo?: string | null,
): Favorito[] {
  if (ehFavorito(lista, caminho)) return lista.filter((f) => f.caminho !== caminho);
  return [...lista, { caminho, titulo: titulo ?? null }];
}

/** Move o item da posição `de` para `para`; índices fora do intervalo devolvem uma cópia igual. */
export function moverFavorito(lista: Favorito[], de: number, para: number): Favorito[] {
  const copia = [...lista];
  const valido = (i: number) => Number.isInteger(i) && i >= 0 && i < lista.length;
  if (!valido(de) || !valido(para) || de === para) return copia;
  const [item] = copia.splice(de, 1);
  if (item === undefined) return copia;
  copia.splice(para, 0, item);
  return copia;
}

/** Diz se o caminho está nos favoritos. */
export function ehFavorito(lista: Favorito[], caminho: string): boolean {
  return lista.some((f) => f.caminho === caminho);
}
