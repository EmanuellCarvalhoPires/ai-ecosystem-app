import { describe, expect, it } from "vitest";
import {
  LIMITE_HISTORICO,
  desfazer,
  iniciarHistorico,
  podeDesfazer,
  podeRefazer,
  refazer,
  registrar,
} from "./historicoCanvas";

describe("historicoCanvas", () => {
  it("desfazer e refazer", () => {
    let h = iniciarHistorico("a");
    expect(podeDesfazer(h)).toBe(false);
    h = registrar(h, "b");
    h = registrar(h, "c");
    expect(h.presente).toBe("c");
    h = desfazer(h);
    expect(h.presente).toBe("b");
    expect(podeRefazer(h)).toBe(true);
    h = desfazer(h);
    expect(h.presente).toBe("a");
    expect(podeDesfazer(h)).toBe(false);
    h = refazer(h);
    h = refazer(h);
    expect(h.presente).toBe("c");
    expect(podeRefazer(h)).toBe(false);
    expect(refazer(h)).toBe(h);
  });

  it("edição nova apaga o futuro", () => {
    let h = registrar(registrar(iniciarHistorico(1), 2), 3);
    h = desfazer(desfazer(h));
    expect(h.futuro).toEqual([2, 3]);
    h = registrar(h, 9);
    expect(h).toEqual({ passado: [1], presente: 9, futuro: [] });
    expect(podeRefazer(h)).toBe(false);
  });

  it("passado limitado a 100", () => {
    let h = iniciarHistorico(0);
    for (let i = 1; i <= 150; i++) h = registrar(h, i);
    expect(LIMITE_HISTORICO).toBe(100);
    expect(h.passado).toHaveLength(100);
    expect(h.passado[0]).toBe(50);
    expect(h.presente).toBe(150);
  });

  it("desfazer sem passado não muda nada", () => {
    const h = iniciarHistorico({ x: 1 });
    expect(desfazer(h)).toBe(h);
  });
});
