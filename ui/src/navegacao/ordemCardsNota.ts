/** Cards do painel lateral da nota (AIE-91), de cima para baixo. A ordem é daqui. */
export const ORDEM_CARDS_NOTA = ["sumario", "agrupamento", "mencoes", "links-saida"] as const;

export type IdCardNota = (typeof ORDEM_CARDS_NOTA)[number];
