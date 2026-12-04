import { describe, expect, it } from "vitest";
import { LEGENDA_CONTEXTO_REGRAS, contextoAlterado, normalizarContexto } from "./contextoRegras";

describe("contexto e regras do ticket", () => {
  it("a legenda explica o uso do campo", () => {
    expect(LEGENDA_CONTEXTO_REGRAS).toContain("A IA deve segui-las");
    expect(LEGENDA_CONTEXTO_REGRAS).toContain("Contexto e Regras do projeto");
  });

  it("normaliza espaços nas pontas", () => {
    expect(normalizarContexto("  regra \n")).toBe("regra");
    expect(normalizarContexto(undefined)).toBe("");
  });

  it("detecta alteração só quando o texto realmente muda", () => {
    expect(contextoAlterado("regra", null)).toBe(false);
    expect(contextoAlterado("regra", " regra ")).toBe(false);
    expect(contextoAlterado(undefined, "")).toBe(false);
    expect(contextoAlterado(undefined, "nova")).toBe(true);
    expect(contextoAlterado("regra", "")).toBe(true);
  });
});
