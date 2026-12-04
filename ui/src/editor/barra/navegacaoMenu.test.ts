import { describe, expect, it } from "vitest";
import { indicePorInicial, proximoIndice } from "./navegacaoMenu";

const nenhum = new Set<number>();

describe("proximoIndice", () => {
  it("ArrowDown avança e dá a volta no fim", () => {
    expect(proximoIndice(0, 4, "ArrowDown", nenhum)).toBe(1);
    expect(proximoIndice(3, 4, "ArrowDown", nenhum)).toBe(0);
  });

  it("ArrowUp recua e dá a volta no começo", () => {
    expect(proximoIndice(2, 4, "ArrowUp", nenhum)).toBe(1);
    expect(proximoIndice(0, 4, "ArrowUp", nenhum)).toBe(3);
  });

  it("sem foco: ArrowDown vai ao primeiro e ArrowUp ao último", () => {
    expect(proximoIndice(-1, 4, "ArrowDown", nenhum)).toBe(0);
    expect(proximoIndice(-1, 4, "ArrowUp", nenhum)).toBe(3);
  });

  it("Home e End vão às pontas", () => {
    expect(proximoIndice(2, 4, "Home", nenhum)).toBe(0);
    expect(proximoIndice(1, 4, "End", nenhum)).toBe(3);
  });

  it("pula itens desabilitados, inclusive nas pontas", () => {
    const desabilitados = new Set([1, 3]);
    expect(proximoIndice(0, 5, "ArrowDown", desabilitados)).toBe(2);
    expect(proximoIndice(2, 5, "ArrowDown", desabilitados)).toBe(4);
    expect(proximoIndice(4, 5, "ArrowDown", desabilitados)).toBe(0);
    expect(proximoIndice(2, 5, "ArrowUp", desabilitados)).toBe(0);
    expect(proximoIndice(0, 5, "Home", new Set([0]))).toBe(1);
    expect(proximoIndice(0, 5, "End", new Set([4]))).toBe(3);
  });

  it("lista vazia ou tudo desabilitado devolve -1", () => {
    expect(proximoIndice(-1, 0, "ArrowDown", nenhum)).toBe(-1);
    expect(proximoIndice(0, 3, "ArrowDown", new Set([0, 1, 2]))).toBe(-1);
    expect(proximoIndice(0, 3, "Home", new Set([0, 1, 2]))).toBe(-1);
  });

  it("com um único item habilitado permanece nele", () => {
    expect(proximoIndice(1, 3, "ArrowDown", new Set([0, 2]))).toBe(1);
  });
});

describe("indicePorInicial", () => {
  const itens = ["Cortar", "Copiar", "Colar", "Trocar"];

  it("acha o próximo item que começa com a letra, sem diferenciar maiúsculas", () => {
    expect(indicePorInicial(itens, "t", -1)).toBe(3);
    expect(indicePorInicial(itens, "C", -1)).toBe(0);
  });

  it("repetir a letra circula entre os itens", () => {
    expect(indicePorInicial(itens, "c", 0)).toBe(1);
    expect(indicePorInicial(itens, "c", 2)).toBe(0);
  });

  it("sem correspondência devolve -1", () => {
    expect(indicePorInicial(itens, "z", 0)).toBe(-1);
    expect(indicePorInicial([], "a", -1)).toBe(-1);
    expect(indicePorInicial(itens, "ab", -1)).toBe(-1);
  });
});
