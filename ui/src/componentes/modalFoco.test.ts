import { describe, expect, it } from "vitest";
import { atalhoGlobalBloqueado, destinoDoTab, proximoFoco, type TeclaPressionada } from "./modalFoco";

function tecla(key: string, extra: Partial<TeclaPressionada> = {}): TeclaPressionada {
  return { key, ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, ...extra };
}

describe("proximoFoco", () => {
  it("cicla para frente", () => {
    expect(proximoFoco(2, 0, false)).toBe(1);
    expect(proximoFoco(2, 1, false)).toBe(0);
  });
  it("cicla para trás com Shift", () => {
    expect(proximoFoco(2, 0, true)).toBe(1);
    expect(proximoFoco(2, 1, true)).toBe(0);
  });
  it("sem foco atual vai ao primeiro ou ao último", () => {
    expect(proximoFoco(3, -1, false)).toBe(0);
    expect(proximoFoco(3, -1, true)).toBe(2);
  });
  it("sem elementos devolve -1", () => {
    expect(proximoFoco(0, -1, false)).toBe(-1);
  });
});

describe("destinoDoTab", () => {
  it("deixa o navegador seguir no meio da ordem", () => {
    expect(destinoDoTab(3, 1, false)).toBeNull();
    expect(destinoDoTab(3, 1, true)).toBeNull();
  });
  it("volta ao primeiro depois do último", () => {
    expect(destinoDoTab(3, 2, false)).toBe(0);
  });
  it("vai ao último com Shift+Tab no primeiro", () => {
    expect(destinoDoTab(3, 0, true)).toBe(2);
  });
  it("foco fora do modal entra pelo primeiro ou pelo último", () => {
    expect(destinoDoTab(3, -1, false)).toBe(0);
    expect(destinoDoTab(3, -1, true)).toBe(2);
  });
  it("com um só elemento, o foco fica nele", () => {
    expect(destinoDoTab(1, 0, false)).toBe(0);
    expect(destinoDoTab(1, 0, true)).toBe(0);
  });
  it("sem elementos devolve -1 (o chamador prende o foco no próprio modal)", () => {
    expect(destinoDoTab(0, -1, false)).toBe(-1);
  });
});

describe("atalhoGlobalBloqueado", () => {
  it("bloqueia Ctrl+Tab, Ctrl+Shift+Tab e Ctrl+W", () => {
    expect(atalhoGlobalBloqueado(tecla("Tab", { ctrlKey: true }), false)).toBe(true);
    expect(atalhoGlobalBloqueado(tecla("Tab", { ctrlKey: true, shiftKey: true }), false)).toBe(true);
    expect(atalhoGlobalBloqueado(tecla("w", { ctrlKey: true }), true)).toBe(true);
    expect(atalhoGlobalBloqueado(tecla("W", { ctrlKey: true }), true)).toBe(true);
  });
  it("bloqueia Ctrl+N e Ctrl+Shift+T", () => {
    expect(atalhoGlobalBloqueado(tecla("n", { ctrlKey: true }), true)).toBe(true);
    expect(atalhoGlobalBloqueado(tecla("T", { ctrlKey: true, shiftKey: true }), true)).toBe(true);
  });
  it("bloqueia Ctrl+Shift+F", () => {
    expect(atalhoGlobalBloqueado(tecla("F", { ctrlKey: true, shiftKey: true }), true)).toBe(true);
  });
  it("Ctrl+O e Ctrl+P só passam nas janelas de busca", () => {
    expect(atalhoGlobalBloqueado(tecla("o", { ctrlKey: true }), false)).toBe(true);
    expect(atalhoGlobalBloqueado(tecla("p", { ctrlKey: true }), false)).toBe(true);
    expect(atalhoGlobalBloqueado(tecla("o", { ctrlKey: true }), true)).toBe(false);
    expect(atalhoGlobalBloqueado(tecla("p", { ctrlKey: true }), true)).toBe(false);
  });
  it("ignora teclas sem Ctrl ou com Alt/Meta", () => {
    expect(atalhoGlobalBloqueado(tecla("Tab"), false)).toBe(false);
    expect(atalhoGlobalBloqueado(tecla("w"), false)).toBe(false);
    expect(atalhoGlobalBloqueado(tecla("w", { ctrlKey: true, altKey: true }), false)).toBe(false);
    expect(atalhoGlobalBloqueado(tecla("w", { ctrlKey: true, metaKey: true }), false)).toBe(false);
  });
  it("não mexe em atalhos de edição (Ctrl+C, Ctrl+V, Ctrl+A)", () => {
    for (const letra of ["c", "v", "a", "x", "z"]) {
      expect(atalhoGlobalBloqueado(tecla(letra, { ctrlKey: true }), false)).toBe(false);
    }
  });
});
