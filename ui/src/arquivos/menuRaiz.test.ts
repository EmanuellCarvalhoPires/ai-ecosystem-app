import { describe, expect, it, vi } from "vitest";
import { cliqueNaAreaVazia, itensMenuRaiz } from "./menuRaiz";

describe("itensMenuRaiz", () => {
  it("oferece as opções de criação da pasta, com ícone", () => {
    const acoes = { novaNota: vi.fn(), novaPasta: vi.fn(), novoKanban: vi.fn(), novoCanvas: vi.fn() };
    const itens = itensMenuRaiz(acoes);
    expect(itens.map((i) => i.id)).toEqual(["nova-nota", "nova-pasta", "novo-kanban", "novo-canvas"]);
    expect(itens.every((i) => i.icone !== undefined)).toBe(true);
    itens.forEach((i) => i.acao());
    expect(acoes.novaNota).toHaveBeenCalledTimes(1);
    expect(acoes.novaPasta).toHaveBeenCalledTimes(1);
    expect(acoes.novoKanban).toHaveBeenCalledTimes(1);
    expect(acoes.novoCanvas).toHaveBeenCalledTimes(1);
  });
});

describe("cliqueNaAreaVazia", () => {
  it("vale só quando o alvo é o próprio elemento da árvore", () => {
    const arvore = {} as EventTarget;
    const linha = {} as EventTarget;
    expect(cliqueNaAreaVazia(arvore, arvore)).toBe(true);
    expect(cliqueNaAreaVazia(linha, arvore)).toBe(false);
    expect(cliqueNaAreaVazia(null, null)).toBe(false);
  });
});
