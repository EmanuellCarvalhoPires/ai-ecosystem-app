/*
 * Posicionamento puro (sem DOM) de menus flutuantes ancorados num botão.
 * Todas as medidas estão em pixels, no sistema de coordenadas da janela.
 */

/** Retângulo na janela (canto superior esquerdo + tamanho). */
export interface Retangulo {
  x: number;
  y: number;
  largura: number;
  altura: number;
}

/** Tamanho de uma caixa. */
export interface Dimensao {
  largura: number;
  altura: number;
}

/** Limita `valor` ao intervalo [minimo, maximo]; se não há intervalo, vale `minimo`. */
function limitar(valor: number, minimo: number, maximo: number): number {
  if (maximo < minimo) return minimo;
  return Math.min(Math.max(valor, minimo), maximo);
}

/**
 * Calcula o canto superior esquerdo do menu: abaixo da âncora, alinhado à esquerda
 * dela. Se não cabe na largura, alinha a borda direita do menu à da âncora; se não
 * cabe embaixo mas cabe em cima, abre acima. Nunca sai da janela (respeita a
 * `margem`); se o menu é maior que a janela, fica na `margem`.
 */
export function posicionarMenu(
  ancora: Retangulo,
  menu: Dimensao,
  janela: Dimensao,
  margem = 8,
): { x: number; y: number } {
  const limiteDireito = janela.largura - margem;
  const limiteInferior = janela.altura - margem;

  let x = ancora.x;
  if (x + menu.largura > limiteDireito) {
    x = ancora.x + ancora.largura - menu.largura;
  }

  let y = ancora.y + ancora.altura;
  if (y + menu.altura > limiteInferior) {
    const acima = ancora.y - menu.altura;
    if (acima >= margem) y = acima;
  }

  return {
    x: limitar(x, margem, limiteDireito - menu.largura),
    y: limitar(y, margem, limiteInferior - menu.altura),
  };
}
