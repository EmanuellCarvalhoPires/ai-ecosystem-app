import { describe, expect, it } from "vitest";
import { LARGURA_MINIMA } from "./estadoCasca";
import {
  LARGURA_BARRA_MODULOS,
  LARGURA_LIMITE_PAINEL_DIREITO,
  LARGURA_MINIMA_CENTRAL,
  larguraEfetivaPaineis,
} from "./larguraPaineis";

describe("larguraEfetivaPaineis", () => {
  it("mantém as larguras pedidas numa janela larga", () => {
    expect(larguraEfetivaPaineis({ esquerda: 322, direita: 300 }, 1440)).toEqual({ esquerda: 322, direita: 300 });
  });

  it("em 720 px com os dois painéis esconde o direito e preserva a área central", () => {
    const r = larguraEfetivaPaineis({ esquerda: 322, direita: 300 }, 720);
    expect(r.direita).toBe(0);
    expect(720 - LARGURA_BARRA_MODULOS - r.esquerda - r.direita).toBeGreaterThanOrEqual(LARGURA_MINIMA_CENTRAL);
  });

  it("qualquer janela com largura <= 860 retorna direita === 0, mesmo com o painel esquerdo fechado", () => {
    for (const largura of [320, 640, 720, 800, LARGURA_LIMITE_PAINEL_DIREITO]) {
      const r = larguraEfetivaPaineis({ esquerda: 0, direita: 320 }, largura);
      expect(r.direita).toBe(0);
    }
    const acima = larguraEfetivaPaineis({ esquerda: 0, direita: 320 }, LARGURA_LIMITE_PAINEL_DIREITO + 1);
    expect(acima.direita).toBe(320);
  });

  it("encolhe o direito até o mínimo antes de escondê-lo", () => {
    const r = larguraEfetivaPaineis({ esquerda: 250, direita: 300 }, 900);
    expect(r.esquerda).toBe(250);
    expect(r.direita).toBe(900 - LARGURA_BARRA_MODULOS - LARGURA_MINIMA_CENTRAL - 250);
    expect(r.direita).toBeGreaterThanOrEqual(LARGURA_MINIMA);
  });

  it("só o painel esquerdo aberto também respeita o piso da área central", () => {
    const r = larguraEfetivaPaineis({ esquerda: 480, direita: 0 }, 720);
    expect(720 - LARGURA_BARRA_MODULOS - r.esquerda).toBeGreaterThanOrEqual(LARGURA_MINIMA_CENTRAL);
    expect(r.esquerda).toBeGreaterThanOrEqual(LARGURA_MINIMA);
  });

  it("painéis fechados continuam com 0", () => {
    expect(larguraEfetivaPaineis({ esquerda: 0, direita: 0 }, 720)).toEqual({ esquerda: 0, direita: 0 });
  });
});
