import { describe, expect, it } from "vitest";
import { definirSecao, inscrever, lerSecoes, secaoAtiva, secaoValida } from "./secoesTela";

describe("secoesTela", () => {
  it("ler seções ignora JSON inválido", () => {
    expect(lerSecoes(null)).toEqual({});
    expect(lerSecoes("{quebrado")).toEqual({});
    expect(lerSecoes("[1,2]")).toEqual({});
    expect(lerSecoes('"texto"')).toEqual({});
  });

  it("ler seções ignora valores que não são texto", () => {
    expect(lerSecoes('{"configuracoes":"cfg-logs","segredos":3,"outra":null}')).toEqual({
      configuracoes: "cfg-logs",
    });
  });

  it("seção salva válida é mantida", () => {
    expect(secaoValida(["a", "b", "c"], "b")).toBe("b");
  });

  it("seção desconhecida volta para a primeira", () => {
    expect(secaoValida(["a", "b", "c"], "z")).toBe("a");
    expect(secaoValida(["a", "b", "c"], undefined)).toBe("a");
  });

  it("definir seção troca a seção ativa mesmo sem localStorage", () => {
    const ids = ["a", "b", "c"];
    definirSecao("segredos", "b");
    expect(secaoAtiva("segredos", ids)).toBe("b");
    definirSecao("segredos", "c");
    expect(secaoAtiva("segredos", ids)).toBe("c");
  });

  it("inscrito é avisado ao definir a seção e deixa de ser avisado ao cancelar", () => {
    let avisos = 0;
    const cancelar = inscrever(() => {
      avisos += 1;
    });
    definirSecao("configuracoes", "a");
    expect(avisos).toBe(1);
    cancelar();
    definirSecao("configuracoes", "b");
    expect(avisos).toBe(1);
  });
});
