import { describe, expect, it } from "vitest";
import { AVISO_SAIDA_CANCELADA, decidirSaida } from "./apiSaida";

describe("apiSaida", () => {
  it("decide_sair_ou_avisar: sai quando todas as notas ficaram salvas", () => {
    expect(decidirSaida(true)).toEqual({ acao: "sair" });
  });

  it("decide_sair_ou_avisar: avisa e fica quando alguma nota não salvou", () => {
    expect(decidirSaida(false)).toEqual({ acao: "avisar", mensagem: AVISO_SAIDA_CANCELADA });
  });
});
