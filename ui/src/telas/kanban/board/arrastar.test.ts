import { describe, expect, it } from "vitest";
import {
  calcularPassoAutoScroll,
  indiceDestinoDeColuna,
  posicaoDeSoltura,
} from "./arrastar";

describe("arrastar", () => {
  it("soltura calcula a posição pelo ponto médio dos cards", () => {
    expect(posicaoDeSoltura([10, 30, 50], 35)).toBe(2);
    expect(posicaoDeSoltura([10, 30, 50], 5)).toBe(0);
    expect(posicaoDeSoltura([10, 30, 50], 60)).toBe(3);
    expect(posicaoDeSoltura([], 25)).toBe(0);
  });

  it("mover coluna para a direita desconta a própria coluna", () => {
    // Coluna 0 solta depois da coluna 1 (fenda = 2) -> destino final 1
    expect(indiceDestinoDeColuna(0, 2)).toBe(1);
    // Coluna 0 solta antes da coluna 1 (fenda = 1) -> mesmo lugar (0)
    expect(indiceDestinoDeColuna(0, 1)).toBe(0);
    // Coluna 2 solta antes da coluna 1 (fenda = 1) -> destino final 1
    expect(indiceDestinoDeColuna(2, 1)).toBe(1);
    // Coluna 1 solta depois da coluna 0 (fenda = 1) -> mesmo lugar (1)
    expect(indiceDestinoDeColuna(1, 1)).toBe(1);
  });

  it("calcularPassoAutoScroll calcula deslocamento apenas perto das bordas", () => {
    // Região central: sem scroll
    expect(calcularPassoAutoScroll(200, 0, 400, 64, 20)).toBe(0);
    // Perto da borda esquerda/superior: negativo, mais rápido quanto mais perto da borda
    const suaveEsq = calcularPassoAutoScroll(50, 0, 400, 64, 20);
    const forteEsq = calcularPassoAutoScroll(5, 0, 400, 64, 20);
    expect(suaveEsq).toBeLessThan(0);
    expect(forteEsq).toBeLessThan(suaveEsq);
    // Perto da borda direita/inferior: positivo, mais rápido quanto mais perto da borda
    const suaveDir = calcularPassoAutoScroll(350, 0, 400, 64, 20);
    const forteDir = calcularPassoAutoScroll(395, 0, 400, 64, 20);
    expect(suaveDir).toBeGreaterThan(0);
    expect(forteDir).toBeGreaterThan(suaveDir);
    // Limites degenerados
    expect(calcularPassoAutoScroll(10, 100, 100, 64, 20)).toBe(0);
  });
});
