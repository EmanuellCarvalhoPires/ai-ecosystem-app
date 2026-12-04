import { describe, expect, it } from "vitest";
import {
  CORES_EDITAVEIS,
  FONTES_NOTA,
  cantoDosRaios,
  estiloDePrevia,
  raiosDoCanto,
  resolverModo,
  tracoDosIcones,
} from "./variaveis";

describe("raiosDoCanto", () => {
  it("calcula a partir de 8", () => {
    expect(raiosDoCanto(8)).toEqual({ "radius-sm": "6px", "radius-md": "8px", "radius-lg": "10px" });
  });
  it("não deixa o pequeno ficar negativo", () => {
    expect(raiosDoCanto(1)["radius-sm"]).toBe("0px");
  });
  it("limita a 16", () => {
    expect(raiosDoCanto(40)["radius-md"]).toBe("16px");
  });
});

describe("cantoDosRaios", () => {
  it("lê o raio médio", () => {
    expect(cantoDosRaios({ "radius-md": "12px" })).toBe(12);
  });
  it("usa 8 sem valor", () => {
    expect(cantoDosRaios({})).toBe(8);
  });
});

describe("tracoDosIcones", () => {
  it("lê o número", () => {
    expect(tracoDosIcones({ "icon-stroke": "2" })).toBe(2);
  });
  it("usa 1.75 se inválido", () => {
    expect(tracoDosIcones({ "icon-stroke": "x" })).toBe(1.75);
  });
});

describe("estiloDePrevia", () => {
  it("prefixa e deixa o modo vencer", () => {
    expect(estiloDePrevia({ bg: "#111111", "radius-md": "8px" }, { bg: "#fbf8f3" })).toEqual({
      "--bg": "#fbf8f3",
      "--radius-md": "8px",
    });
  });
});

describe("resolverModo", () => {
  it("resolve as combinações", () => {
    expect(resolverModo("claro", true)).toBe("light");
    expect(resolverModo("escuro", false)).toBe("dark");
    expect(resolverModo("sistema", true)).toBe("dark");
    expect(resolverModo("sistema", false)).toBe("light");
  });
});

describe("listas", () => {
  it("tem 15 cores editáveis", () => {
    expect(CORES_EDITAVEIS).toHaveLength(15);
  });
  it("a fonte da nota começa igual à interface", () => {
    expect(FONTES_NOTA[0].valor).toBe("var(--font-sans)");
  });
});
