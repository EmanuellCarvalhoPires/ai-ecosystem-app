import { describe, expect, it } from "vitest";
import { contraste, formatarContraste, luminancia, normalizarHex } from "./cores";

describe("normalizarHex", () => {
  it("expande a forma curta", () => {
    expect(normalizarHex("#ABC")).toBe("#aabbcc");
  });
  it("tira espaços e põe em minúsculas", () => {
    expect(normalizarHex(" #9C5030 ")).toBe("#9c5030");
  });
  it("rejeita valores inválidos", () => {
    expect(normalizarHex("azul")).toBeNull();
    expect(normalizarHex("#12")).toBeNull();
    expect(normalizarHex("#1234567")).toBeNull();
  });
});

describe("contraste", () => {
  it("preto sobre branco é 21", () => {
    expect(contraste("#000000", "#ffffff")).toBeCloseTo(21, 5);
  });
  it("texto do tema sobre o fundo fica na faixa esperada", () => {
    const valor = contraste("#332c25", "#fbf8f3");
    expect(valor).toBeGreaterThan(12.5);
    expect(valor).toBeLessThan(13.2);
  });
  it("é simétrico", () => {
    expect(contraste("#332c25", "#fbf8f3")).toBe(contraste("#fbf8f3", "#332c25"));
  });
});

describe("formatarContraste", () => {
  it("usa vírgula e uma casa", () => {
    expect(formatarContraste(12.84)).toBe("12,8:1");
    expect(formatarContraste(21)).toBe("21,0:1");
  });
});

describe("luminancia", () => {
  it("lança com cor inválida", () => {
    expect(() => luminancia("x")).toThrow("Cor inválida: x");
  });
});
