import { describe, expect, it, vi } from "vitest";
import {
  acaoDoEventoHistorico,
  ehCampoEditavel,
  textoAvisoHistorico,
  tratarAtalhoHistorico,
} from "./atalhoHistorico";
import { criarGerenciadorHistorico } from "./historicoAcoes";

function elemento(tag: string, atributos: Record<string, string> = {}, editavel = false) {
  return {
    tagName: tag.toUpperCase(),
    isContentEditable: editavel,
    getAttribute: (nome: string) => atributos[nome] ?? null,
  };
}

const base = { key: "z", ctrlKey: true, shiftKey: false, altKey: false, metaKey: false };

describe("atalhos do histórico", () => {
  it("reconhece Ctrl+Z, Ctrl+Shift+Z e Ctrl+Y", () => {
    expect(acaoDoEventoHistorico(base)).toBe("desfazer");
    expect(acaoDoEventoHistorico({ ...base, shiftKey: true, key: "Z" })).toBe("refazer");
    expect(acaoDoEventoHistorico({ ...base, key: "y" })).toBe("refazer");
    expect(acaoDoEventoHistorico({ ...base, key: "y", shiftKey: true })).toBeNull();
    expect(acaoDoEventoHistorico({ ...base, ctrlKey: false })).toBeNull();
    expect(acaoDoEventoHistorico({ ...base, altKey: true })).toBeNull();
    expect(acaoDoEventoHistorico({ ...base, key: "x" })).toBeNull();
  });

  it("reconhece campos de texto editáveis", () => {
    expect(ehCampoEditavel(elemento("input"))).toBe(true);
    expect(ehCampoEditavel(elemento("input", { type: "search" }))).toBe(true);
    expect(ehCampoEditavel(elemento("textarea"))).toBe(true);
    expect(ehCampoEditavel(elemento("input", { type: "checkbox" }))).toBe(false);
    expect(ehCampoEditavel(elemento("button"))).toBe(false);
    expect(ehCampoEditavel(null)).toBe(false);
    expect(ehCampoEditavel(elemento("div", {}, true))).toBe(true);
    expect(ehCampoEditavel(elemento("div", { contenteditable: "true" }))).toBe(true);
  });

  it("escreve o aviso sem emoji", () => {
    expect(textoAvisoHistorico("desfeito", "mover card")).toBe("Desfeito: mover card");
    expect(textoAvisoHistorico("refeito", "mover card")).toBe("Refeito: mover card");
  });

  it("desfaz fora de campo de texto e avisa", async () => {
    const g = criarGerenciadorHistorico();
    const desfazer = vi.fn();
    g.ativarContexto("c");
    g.registrarNoAtivo({ rotulo: "mover card", desfazer, refazer: vi.fn() });
    const avisar = vi.fn();
    const consumido = tratarAtalhoHistorico(base, {
      gerenciador: g,
      elementoFocado: elemento("body"),
      haCamadaAberta: false,
      avisar,
      mensagemDeErro: String,
    });
    expect(consumido).toBe(true);
    await vi.waitFor(() => expect(avisar).toHaveBeenCalled());
    expect(desfazer).toHaveBeenCalledTimes(1);
    expect(avisar.mock.calls[0][0]).toBe("Desfeito: mover card");
  });

  it("deixa o desfazer nativo com o campo de texto focado ou com diálogo aberto", () => {
    const g = criarGerenciadorHistorico();
    g.ativarContexto("c");
    const deps = { gerenciador: g, avisar: vi.fn(), mensagemDeErro: String };
    expect(
      tratarAtalhoHistorico(base, { ...deps, elementoFocado: elemento("textarea"), haCamadaAberta: false }),
    ).toBe(false);
    expect(tratarAtalhoHistorico(base, { ...deps, elementoFocado: elemento("body"), haCamadaAberta: true })).toBe(false);
  });

  it("não consome o atalho sem contexto ativo", () => {
    const g = criarGerenciadorHistorico();
    expect(
      tratarAtalhoHistorico(base, {
        gerenciador: g,
        elementoFocado: elemento("body"),
        haCamadaAberta: false,
        avisar: vi.fn(),
        mensagemDeErro: String,
      }),
    ).toBe(false);
  });

  it("avisa erro quando a ação não pode ser desfeita", async () => {
    const g = criarGerenciadorHistorico();
    g.ativarContexto("c");
    g.registrarNoAtivo({
      rotulo: "mover card",
      desfazer: () => Promise.reject(new Error("card sumiu")),
      refazer: vi.fn(),
    });
    const avisar = vi.fn();
    tratarAtalhoHistorico(base, {
      gerenciador: g,
      elementoFocado: null,
      haCamadaAberta: false,
      avisar,
      mensagemDeErro: (e) => (e instanceof Error ? e.message : String(e)),
    });
    await vi.waitFor(() => expect(avisar).toHaveBeenCalled());
    expect(avisar.mock.calls[0][0]).toBe("Não foi possível desfazer (mover card): card sumiu");
    expect(avisar.mock.calls[0][1]).toEqual({ tipo: "erro" });
  });
});
