// Medidas do widget de Foco (em px lógicos) e a conta do tamanho da janela quando o card cresce a
// partir da bolinha. Funções puras. O comando `janela_flutuante_tamanho` mantém o canto superior
// direito fixo (âncora "cima-direita"): a bolinha (a pílula) fica no topo da janela e não sai do
// lugar quando a janela cresce para baixo e para a esquerda; o card abre embaixo dela.
//
// Contrato com o Rust: a janela da bolinha mede `LARGURA_BOLINHA + 2 * MARGEM_BOLINHA` por
// `ALTURA_BOLINHA + 2 * MARGEM_BOLINHA`, igual a `TAMANHO_BOLINHA` de `crates/sticky/src/janelas.rs`.
// As três constantes abaixo são literais numéricos de propósito: o teste do Rust as lê daqui.

/** Largura do card do widget. */
export const LARGURA_CARD = 320;
/** Largura da pílula da bolinha (fixa: não muda entre estados, para a janela não redimensionar). */
export const LARGURA_BOLINHA = 172;
/** Altura da pílula da bolinha. */
export const ALTURA_BOLINHA = 48;
/** Margem em volta da pílula dentro da janela (para a sombra e o halo não serem cortados). */
export const MARGEM_BOLINHA = 4;
/** Largura da janela no modo bolinha (igual à largura de `TAMANHO_BOLINHA` do Rust). */
export const LARGURA_JANELA_BOLINHA = LARGURA_BOLINHA + 2 * MARGEM_BOLINHA;
/** Altura da janela no modo bolinha (igual à altura de `TAMANHO_BOLINHA` do Rust). */
export const ALTURA_JANELA_BOLINHA = ALTURA_BOLINHA + 2 * MARGEM_BOLINHA;
/** Espaço entre o card e a bolinha. */
export const ESPACO_CARD_BOLINHA = 8;
/** Altura máxima do card com a fila aberta. */
export const ALTURA_MAXIMA_CARD = 460;
/** Duração da saída do card (escala + opacidade), antes de a janela voltar a encolher. */
export const SAIDA_CARD_MS = 220;

export interface TamanhoJanela {
  largura: number;
  altura: number;
}

/** Tamanho da janela com o card aberto sob a bolinha (card alinhado à direita da bolinha). */
export function tamanhoComCardAberto(alturaCard: number): TamanhoJanela {
  const altura = Math.ceil(alturaCard);
  return {
    largura: LARGURA_CARD + 2 * MARGEM_BOLINHA,
    altura: MARGEM_BOLINHA + ALTURA_BOLINHA + ESPACO_CARD_BOLINHA + altura + MARGEM_BOLINHA,
  };
}

/** Tamanho da janela só com a bolinha. */
export function tamanhoSoBolinha(): TamanhoJanela {
  return { largura: LARGURA_JANELA_BOLINHA, altura: ALTURA_JANELA_BOLINHA };
}
