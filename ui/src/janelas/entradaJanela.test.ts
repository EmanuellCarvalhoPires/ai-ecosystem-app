import { describe, expect, it } from "vitest";
import { interpretarJanela } from "./entradaJanela";

describe("entrada das janelas flutuantes", () => {
  it("reconhece a janela de Foco", () => {
    expect(interpretarJanela("?janela=foco")).toEqual({ tipo: "foco" });
  });

  it("reconhece a nota pela forma do ADR, com o id decodificado", () => {
    expect(interpretarJanela("?janela=sticky&id=Revis%C3%A3o%20%26%20PR%2052")).toEqual({
      tipo: "nota",
      notaId: "Revisão & PR 52",
      rotulo: null,
    });
  });

  it("reconhece a nota pelo rótulo sticky-<slug>", () => {
    expect(interpretarJanela("?janela=sticky-checklist-da-release")).toEqual({
      tipo: "nota",
      notaId: null,
      rotulo: "sticky-checklist-da-release",
    });
    expect(interpretarJanela("?janela=sticky-x&id=Nota%20X")).toEqual({
      tipo: "nota",
      notaId: "Nota X",
      rotulo: "sticky-x",
    });
  });

  it("ignora id vazio e URLs que não são janelas flutuantes", () => {
    expect(interpretarJanela("?janela=sticky&id=")).toEqual({ tipo: "nota", notaId: null, rotulo: null });
    expect(interpretarJanela("")).toBeNull();
    expect(interpretarJanela("?outra=1")).toBeNull();
    expect(interpretarJanela("?janela=sticky-")).toBeNull();
    expect(interpretarJanela("?janela=desconhecida")).toBeNull();
  });
});
