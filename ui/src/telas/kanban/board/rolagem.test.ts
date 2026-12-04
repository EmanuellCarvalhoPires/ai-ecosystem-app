import { describe, expect, it } from "vitest";
import {
  POLEGAR_MINIMO,
  calcularPolegar,
  deslocamentoDaRoda,
  rolagemDaPagina,
  rolagemDoArraste,
} from "./rolagem";

const MEDIDAS = { visivel: 200, total: 800, trilho: 200 };

describe("calcularPolegar", () => {
  it("não mostra barra quando o conteúdo cabe ou sobra só o arredondamento", () => {
    expect(calcularPolegar({ visivel: 200, total: 200, trilho: 200 }, 0)).toBeNull();
    expect(calcularPolegar({ visivel: 200, total: 201, trilho: 200 }, 0)).toBeNull();
    expect(calcularPolegar({ visivel: 0, total: 0, trilho: 0 }, 0)).toBeNull();
  });

  it("é proporcional à área visível e acompanha a rolagem", () => {
    expect(calcularPolegar(MEDIDAS, 0)).toEqual({ tamanho: 50, posicao: 0 });
    expect(calcularPolegar(MEDIDAS, 300)).toEqual({ tamanho: 50, posicao: 75 });
    expect(calcularPolegar(MEDIDAS, 600)).toEqual({ tamanho: 50, posicao: 150 });
  });

  it("respeita o tamanho mínimo e não sai do trilho", () => {
    const longo = { visivel: 200, total: 20_000, trilho: 200 };
    expect(calcularPolegar(longo, 0)?.tamanho).toBe(POLEGAR_MINIMO);
    expect(calcularPolegar(longo, 99_999)?.posicao).toBe(200 - POLEGAR_MINIMO);
    expect(calcularPolegar(longo, -50)?.posicao).toBe(0);
    expect(calcularPolegar({ visivel: 10, total: 100, trilho: 10 }, 0)?.tamanho).toBe(10);
  });
});

describe("rolagemDoArraste", () => {
  it("leva o conteúdo na proporção do curso do polegar", () => {
    expect(rolagemDoArraste(MEDIDAS, 0, 75)).toBe(300);
    expect(rolagemDoArraste(MEDIDAS, 300, -75)).toBe(0);
  });

  it("para nas pontas", () => {
    expect(rolagemDoArraste(MEDIDAS, 0, 1_000)).toBe(600);
    expect(rolagemDoArraste(MEDIDAS, 600, -1_000)).toBe(0);
  });

  it("não mexe quando não há o que rolar", () => {
    expect(rolagemDoArraste({ visivel: 200, total: 200, trilho: 200 }, 0, 40)).toBe(0);
    expect(rolagemDoArraste({ visivel: 10, total: 100, trilho: 10 }, 5, 40)).toBe(5);
  });
});

describe("rolagemDaPagina", () => {
  it("avança ou volta uma página na direção do clique", () => {
    expect(rolagemDaPagina(MEDIDAS, 0, 180)).toBe(180);
    expect(rolagemDaPagina(MEDIDAS, 300, 5)).toBe(120);
    expect(rolagemDaPagina(MEDIDAS, 500, 199)).toBe(600);
  });
});

describe("deslocamentoDaRoda", () => {
  const giro = { deltaX: 0, deltaY: 100, deltaMode: 0, shiftKey: false };

  it("na vertical usa o giro comum e deixa o Shift para a rolagem horizontal", () => {
    expect(deslocamentoDaRoda("y", giro, 200)).toBe(100);
    expect(deslocamentoDaRoda("y", { ...giro, shiftKey: true }, 200)).toBe(0);
  });

  it("na horizontal usa o giro lateral ou Shift com a roda comum", () => {
    expect(deslocamentoDaRoda("x", giro, 200)).toBe(0);
    expect(deslocamentoDaRoda("x", { ...giro, shiftKey: true }, 200)).toBe(100);
    expect(deslocamentoDaRoda("x", { ...giro, deltaX: -40 }, 200)).toBe(-40);
  });

  it("converte linhas e páginas em pixels", () => {
    expect(deslocamentoDaRoda("y", { ...giro, deltaY: 3, deltaMode: 1 }, 200)).toBe(48);
    expect(deslocamentoDaRoda("y", { ...giro, deltaY: 1, deltaMode: 2 }, 200)).toBe(200);
  });
});
