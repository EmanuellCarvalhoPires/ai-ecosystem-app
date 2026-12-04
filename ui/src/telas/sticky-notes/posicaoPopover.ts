// Posição de menus e popovers que abrem a partir de um botão: nada pode ser desenhado fora da
// janela. A conta é pura (sem DOM): devolve se abre para baixo ou para cima, a altura máxima (com
// rolagem interna) e o deslocamento horizontal que traz o popover para dentro da janela.

export interface Retangulo {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

export interface Medida {
  largura: number;
  altura: number;
}

export interface PosicaoPopover {
  vertical: "baixo" | "cima";
  /** Altura máxima do popover no lado escolhido; o excesso rola dentro dele. */
  maxAltura: number;
  /** Quanto empurrar na horizontal (px; positivo = para a direita) para ficar dentro da janela. */
  deslocamentoX: number;
}

/** Margem mínima entre o popover e a borda da janela. */
export const MARGEM_POPOVER = 8;
/** Espaço entre o botão e o popover (igual ao `--space-1` do tema). */
export const FOLGA_POPOVER = 4;

/**
 * Escolhe onde abrir um popover de tamanho natural `tamanho` a partir do botão `ancora`, numa
 * janela de `area`. Alinha à borda `alinhar` do botão e corrige se sair da janela. Abre para baixo
 * se couber; senão, para o lado com mais espaço (limitando a altura).
 */
export function posicionarPopover(
  ancora: Retangulo,
  tamanho: Medida,
  area: Medida,
  alinhar: "direita" | "esquerda",
  margem: number = MARGEM_POPOVER,
  folga: number = FOLGA_POPOVER,
): PosicaoPopover {
  const espacoBaixo = Math.max(0, area.altura - ancora.bottom - folga - margem);
  const espacoCima = Math.max(0, ancora.top - folga - margem);
  const cabeEmbaixo = tamanho.altura <= espacoBaixo;
  const vertical: "baixo" | "cima" = cabeEmbaixo ? "baixo" : espacoCima > espacoBaixo ? "cima" : "baixo";
  const espaco = vertical === "baixo" ? espacoBaixo : espacoCima;

  const largura = Math.min(tamanho.largura, Math.max(0, area.largura - 2 * margem));
  const esquerdaNatural = alinhar === "direita" ? ancora.right - largura : ancora.left;
  const esquerdaFinal = Math.min(Math.max(esquerdaNatural, margem), Math.max(margem, area.largura - margem - largura));

  return {
    vertical,
    maxAltura: Math.floor(espaco),
    deslocamentoX: Math.round(esquerdaFinal - esquerdaNatural),
  };
}
