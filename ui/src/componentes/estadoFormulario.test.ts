import { describe, expect, it } from "vitest";
import {
  contarErros,
  idsDeApoio,
  itemJaExiste,
  mensagemAtualizado,
  mensagemSalvo,
  primeiroCampoComErro,
  resumoDeErros,
  semErroDoCampo,
  valoresIguais,
} from "./estadoFormulario";

describe("valoresIguais (estado sujo)", () => {
  it("valores simples iguais não estão sujos", () => {
    expect(valoresIguais("a", "a")).toBe(true);
    expect(valoresIguais(3, 3)).toBe(true);
    expect(valoresIguais(true, true)).toBe(true);
    expect(valoresIguais(null, null)).toBe(true);
  });

  it("valores simples diferentes estão sujos", () => {
    expect(valoresIguais("a", "b")).toBe(false);
    expect(valoresIguais("1", 1)).toBe(false);
    expect(valoresIguais(null, "")).toBe(false);
    expect(valoresIguais(false, true)).toBe(false);
  });

  it("compara listas na ordem e no tamanho", () => {
    expect(valoresIguais(["a", "b"], ["a", "b"])).toBe(true);
    expect(valoresIguais(["a", "b"], ["b", "a"])).toBe(false);
    expect(valoresIguais(["a"], ["a", "b"])).toBe(false);
    expect(valoresIguais([], [])).toBe(true);
  });

  it("compara objetos sem depender da ordem das chaves", () => {
    expect(valoresIguais({ a: 1, b: "x" }, { b: "x", a: 1 })).toBe(true);
    expect(valoresIguais({ a: 1 }, { a: 2 })).toBe(false);
    expect(valoresIguais({ a: 1 }, { a: 1, b: 2 })).toBe(false);
    expect(valoresIguais({ a: 1, b: undefined }, { a: 1, c: undefined })).toBe(false);
  });

  it("compara estruturas aninhadas, como o formulário inteiro", () => {
    const inicial = { debounce: "4", pastas: ["a"], interpretadores: { python: "" } };
    expect(valoresIguais(inicial, { debounce: "4", pastas: ["a"], interpretadores: { python: "" } })).toBe(true);
    expect(valoresIguais(inicial, { debounce: "4", pastas: ["a", "b"], interpretadores: { python: "" } })).toBe(false);
    expect(valoresIguais(inicial, { debounce: "4", pastas: ["a"], interpretadores: { python: "py" } })).toBe(false);
  });

  it("voltar ao valor inicial desfaz o estado sujo", () => {
    const inicial = { nome: "x" };
    const editado = { nome: "xy" };
    const revertido = { nome: "x" };
    expect(valoresIguais(inicial, editado)).toBe(false);
    expect(valoresIguais(inicial, revertido)).toBe(true);
  });
});

describe("erros por campo", () => {
  it("conta só mensagens preenchidas", () => {
    expect(contarErros({})).toBe(0);
    expect(contarErros({ a: "ruim", b: "" })).toBe(1);
    expect(contarErros({ a: "ruim", b: "pior" })).toBe(2);
  });

  it("acha o primeiro campo inválido na ordem da tela", () => {
    const erros = { dias: "fora da faixa", debounce: "fora da faixa" };
    expect(primeiroCampoComErro(erros, ["debounce", "dias"])).toBe("debounce");
    expect(primeiroCampoComErro(erros, ["dias", "debounce"])).toBe("dias");
  });

  it("devolve um campo mesmo fora da ordem declarada, e null sem erro", () => {
    expect(primeiroCampoComErro({ extra: "x" }, ["a", "b"])).toBe("extra");
    expect(primeiroCampoComErro({}, ["a"])).toBeNull();
    expect(primeiroCampoComErro({ a: "" }, ["a"])).toBeNull();
  });

  it("resumo conforme a quantidade de erros", () => {
    expect(resumoDeErros({})).toBeNull();
    expect(resumoDeErros({ a: "x" })).toBe("Corrija o campo destacado antes de salvar.");
    expect(resumoDeErros({ a: "x", b: "y" })).toBe("Corrija os 2 campos destacados antes de salvar.");
  });

  it("remove o erro de um campo sem alterar o original", () => {
    const erros = { a: "x", b: "y" };
    const novo = semErroDoCampo(erros, "a");
    expect(novo).toEqual({ b: "y" });
    expect(erros).toEqual({ a: "x", b: "y" });
    expect(semErroDoCampo(erros, "c")).toBe(erros);
  });
});

describe("mensagemSalvo", () => {
  it("mostra a hora com dois dígitos", () => {
    expect(mensagemSalvo(new Date(2026, 10, 18, 9, 5))).toBe("Alterações salvas às 09:05.");
  });

  it("acrescenta o complemento", () => {
    expect(mensagemSalvo(new Date(2026, 10, 18, 22, 56), "Vale já.")).toBe("Alterações salvas às 22:56. Vale já.");
  });
});

describe("apoio dos campos", () => {
  it("liga ajuda e erro pelo aria-describedby", () => {
    expect(idsDeApoio("c", false, false)).toBeUndefined();
    expect(idsDeApoio("c", true, false)).toBe("c-ajuda");
    expect(idsDeApoio("c", false, true)).toBe("c-erro");
    expect(idsDeApoio("c", true, true)).toBe("c-ajuda c-erro");
  });

  it("item repetido ignora maiúsculas e espaços", () => {
    expect(itemJaExiste(["C:/Projetos"], " c:/projetos ")).toBe(true);
    expect(itemJaExiste(["a"], "b")).toBe(false);
  });

  it("mensagem de atualizar traz a hora", () => {
    expect(mensagemAtualizado(new Date(2026, 10, 18, 7, 3))).toBe("Estado atualizado às 07:03.");
  });
});
