import { describe, expect, it } from "vitest";
import { equivalenteEmTokens, validarLimiteResposta } from "./limiteResposta";

describe("limite de resposta", () => {
  it("aceita valores a partir do piso, com ou sem ponto de milhar", () => {
    expect(validarLimiteResposta("1000", 1000)).toEqual({ ok: true, valor: 1000 });
    expect(validarLimiteResposta(" 40.000 ", 1000)).toEqual({ ok: true, valor: 40000 });
  });

  it("recusa abaixo do piso com mensagem que cita o mínimo", () => {
    expect(validarLimiteResposta("999", 1000)).toEqual({ ok: false, erro: "Use pelo menos 1.000 caracteres." });
    expect(validarLimiteResposta("0", 1000).ok).toBe(false);
  });

  it("recusa vazio, texto, negativo e decimal", () => {
    expect(validarLimiteResposta("", 1000).ok).toBe(false);
    expect(validarLimiteResposta("abc", 1000).ok).toBe(false);
    expect(validarLimiteResposta("-5000", 1000).ok).toBe(false);
    expect(validarLimiteResposta("5000,5", 1000).ok).toBe(false);
  });

  it("mostra o equivalente aproximado em tokens", () => {
    expect(equivalenteEmTokens(40000)).toBe("Cada página tem até 40.000 caracteres (~10.000 tokens).");
  });
});
