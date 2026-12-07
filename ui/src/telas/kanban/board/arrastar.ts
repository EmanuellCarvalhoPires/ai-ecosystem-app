/**
 * Calcula a posição de inserção (0..pontosMedios.length) a partir da coordenada Y
 * do ponteiro comparada ao ponto médio vertical de cada card visível.
 */
export function posicaoDeSoltura(pontosMedios: number[], y: number): number {
  for (let i = 0; i < pontosMedios.length; i++) {
    if (y < pontosMedios[i]) return i;
  }
  return pontosMedios.length;
}

/**
 * Índice final ao mover uma coluna da posição `origem` para a fenda `soltura`
 * (onde `soltura` é `indiceColunaAlvo` antes ou `indiceColunaAlvo + 1` depois).
 * Mover para a direita desconta a própria coluna removida.
 */
export function indiceDestinoDeColuna(origem: number, soltura: number): number {
  let destino = soltura;
  if (origem < destino) destino -= 1;
  return Math.max(0, destino);
}

/**
 * Mapeia a coordenada Y de soltura nos cards visíveis para o índice real dentro de
 * `coluna.cards` (ignorando cards filtrados ou em arraste no cálculo visual).
 */
export function calcularSolturaNaColuna(
  pontosMediosVisiveis: number[],
  indicesReaisVisiveis: number[],
  totalCards: number,
  y: number,
): { indiceBruto: number; posicaoVisual: number } {
  const posicaoVisual = posicaoDeSoltura(pontosMediosVisiveis, y);
  if (posicaoVisual < indicesReaisVisiveis.length) {
    return {
      indiceBruto: indicesReaisVisiveis[posicaoVisual],
      posicaoVisual,
    };
  }
  return {
    indiceBruto: totalCards,
    posicaoVisual: indicesReaisVisiveis.length,
  };
}

/** Encontra o nome da coluna cujo centro horizontal está mais próximo de `x`. */
export function colunaMaisProximaPorX(
  colunas: ReadonlyArray<{ nome: string; centroX: number }>,
  x: number,
): string | null {
  let maisProxima: string | null = null;
  let menorDistancia = Infinity;
  for (const col of colunas) {
    const dist = Math.abs(x - col.centroX);
    if (dist < menorDistancia) {
      menorDistancia = dist;
      maisProxima = col.nome;
    }
  }
  return maisProxima;
}

/**
 * Calcula o deslocamento de auto-scroll (em pixels) quando o ponteiro se aproxima
 * das bordas durante drag-and-drop. Retorna negativo perto do início, positivo perto do fim
 * e `0` fora das margens.
 */
export function calcularPassoAutoScroll(
  posicaoCursor: number,
  inicioBorda: number,
  fimBorda: number,
  margemPx = 64,
  velocidadeMaxPx = 18,
): number {
  if (fimBorda <= inicioBorda || margemPx <= 0 || velocidadeMaxPx <= 0) return 0;

  const limiteInicio = inicioBorda + margemPx;
  if (posicaoCursor < limiteInicio) {
    const proporcao = Math.min(1, Math.max(0, (limiteInicio - posicaoCursor) / margemPx));
    return proporcao > 0 ? -Math.max(1, Math.ceil(proporcao * velocidadeMaxPx)) : 0;
  }

  const limiteFim = fimBorda - margemPx;
  if (posicaoCursor > limiteFim) {
    const proporcao = Math.min(1, Math.max(0, (posicaoCursor - limiteFim) / margemPx));
    return proporcao > 0 ? Math.max(1, Math.ceil(proporcao * velocidadeMaxPx)) : 0;
  }

  return 0;
}
