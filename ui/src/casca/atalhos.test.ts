import { describe, expect, it, vi } from "vitest";
import {
  agruparAtalhos,
  atalhoDoComando,
  casaEventoTeclado,
  comandoDoEventoTeclado,
  filtrarAtalhos,
  listarTodosAtalhos,
  partesDoAtalho,
  REGISTRO_ATALHOS,
} from "./atalhos";
import type { Comando } from "./comandos";

describe("atalhos compartilhados", () => {
  it("contém Ctrl+P, Ctrl+F, F2, Delete e atalhos do canvas e grafo no registro único", () => {
    expect(atalhoDoComando("abrir-paleta")).toBe("Ctrl+P");
    expect(atalhoDoComando("abrir-nota")).toBe("Ctrl+O");
    expect(atalhoDoComando("buscar-no-arquivo")).toBe("Ctrl+F");
    const ids = new Set(REGISTRO_ATALHOS.map((a) => a.id));
    expect(ids.has("abrir-paleta")).toBe(true);
    expect(ids.has("buscar-no-arquivo")).toBe(true);
    expect(ids.has("arvore-renomear")).toBe(true);
    expect(ids.has("arvore-excluir")).toBe(true);
    expect(ids.has("canvas-selecionar-tudo")).toBe(true);
    expect(ids.has("grafo-enquadrar")).toBe(true);
  });

  it("separa as teclas de um atalho", () => {
    expect(partesDoAtalho("Ctrl+Shift+Tab")).toEqual(["Ctrl", "Shift", "Tab"]);
    expect(partesDoAtalho("Ctrl+Shift+.")).toEqual(["Ctrl", "Shift", "."]);
    expect(partesDoAtalho("F2")).toEqual(["F2"]);
    expect(partesDoAtalho("+")).toEqual(["+"]);
  });

  it("casa evento de teclado com atalho", () => {
    expect(
      casaEventoTeclado("Ctrl+P", { key: "p", ctrlKey: true, shiftKey: false, altKey: false, metaKey: false }),
    ).toBe(true);
    expect(
      casaEventoTeclado("Ctrl+P", { key: "p", ctrlKey: true, shiftKey: true, altKey: false, metaKey: false }),
    ).toBe(false);
    expect(
      casaEventoTeclado("Ctrl+Shift+Tab", {
        key: "Tab",
        ctrlKey: true,
        shiftKey: true,
        altKey: false,
        metaKey: false,
      }),
    ).toBe(true);
    expect(
      casaEventoTeclado("Esc", { key: "Escape", ctrlKey: false, shiftKey: false, altKey: false, metaKey: false }),
    ).toBe(true);
  });

  it("acha o comando registrado a partir do evento de teclado", () => {
    const fnP = vi.fn();
    const fnF = vi.fn();
    const comandos: Comando[] = [
      { id: "abrir-paleta", rotulo: "Abrir paleta", atalho: "Ctrl+P", executar: fnP },
      { id: "buscar-no-cofre", rotulo: "Buscar", atalho: "Ctrl+Shift+F", executar: fnF },
    ];
    const achado = comandoDoEventoTeclado(comandos, {
      key: "F",
      ctrlKey: true,
      shiftKey: true,
      altKey: false,
      metaKey: false,
    });
    expect(achado?.id).toBe("buscar-no-cofre");
  });

  it("filtra e agrupa atalhos por ação, tecla ou grupo", () => {
    const todos = listarTodosAtalhos([]);
    const buscaF2 = filtrarAtalhos(todos, "f2");
    expect(buscaF2.map((a) => a.id)).toEqual(["arvore-renomear"]);
    const buscaCanvas = filtrarAtalhos(todos, "canvas");
    expect(agruparAtalhos(buscaCanvas).map((g) => g.grupo)).toEqual(["Canvas"]);
  });

  it("não lista atalhos de ditado sem tratador (F9 / Shift+F9) e mantém Esc", () => {
    const ids = new Set(REGISTRO_ATALHOS.map((a) => a.id));
    expect(ids.has("ditado-handy")).toBe(false);
    expect(ids.has("ditado-sistema")).toBe(false);
    expect(filtrarAtalhos(REGISTRO_ATALHOS, "F9")).toEqual([]);
    expect(ids.has("geral-fechar-modal")).toBe(true);
  });
});
