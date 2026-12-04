/** Minúsculas e sem acentos (decomposição NFD sem as marcas combinantes). */
export function normalizarBusca(texto: string): string {
  return texto.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
}

/** Indica se o caractere (já normalizado) faz parte de uma palavra. */
function ehCaractereDePalavra(c: string): boolean {
  return /[\p{L}\p{N}]/u.test(c);
}

/**
 * Pontua a busca aproximada: as letras da consulta precisam aparecer em ordem
 * no texto (subsequência), sem diferenciar maiúsculas nem acentos.
 * Consulta vazia vale 0; sem subsequência devolve null. Pontos: +10 por letra
 * que começa uma palavra, +5 por letra logo após a letra anterior da consulta e
 * -1 por letra do texto pulada entre duas letras casadas. Maior é melhor.
 */
export function pontuarAproximado(texto: string, consulta: string): number | null {
  const alvo = normalizarBusca(texto);
  const busca = normalizarBusca(consulta).replace(/\s+/g, "");
  if (busca.length === 0) return 0;

  let pontos = 0;
  let posicao = 0;
  let anterior = -1;
  for (const letra of busca) {
    const achada = alvo.indexOf(letra, posicao);
    if (achada === -1) return null;
    if (achada === 0 || !ehCaractereDePalavra(alvo[achada - 1] ?? "")) pontos += 10;
    if (anterior !== -1) {
      if (achada === anterior + 1) pontos += 5;
      else pontos -= achada - anterior - 1;
    }
    anterior = achada;
    posicao = achada + letra.length;
  }
  return pontos;
}
