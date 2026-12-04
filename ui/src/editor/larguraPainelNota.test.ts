import { afterEach, describe, expect, it, vi } from "vitest";
import {
  CHAVE_LARGURA_PAINEL_NOTA,
  LARGURA_MAXIMA_PAINEL_NOTA,
  LARGURA_MINIMA_PAINEL_NOTA,
  LARGURA_PADRAO_PAINEL_NOTA,
  gravarLarguraPainelNota,
  lerLarguraPainelNota,
  limitarLarguraPainelNota,
} from "./larguraPainelNota";

function armazenamentoFalso(inicial: Record<string, string> = {}) {
  const dados = { ...inicial };
  vi.stubGlobal("window", {
    localStorage: {
      getItem: (k: string) => dados[k] ?? null,
      setItem: (k: string, v: string) => {
        dados[k] = v;
      },
    },
  });
  return dados;
}

afterEach(() => vi.unstubAllGlobals());

describe("largura da coluna lateral da nota", () => {
  it("limita entre o mínimo e o máximo e trata valor inválido", () => {
    expect(limitarLarguraPainelNota(10)).toBe(LARGURA_MINIMA_PAINEL_NOTA);
    expect(limitarLarguraPainelNota(5000)).toBe(LARGURA_MAXIMA_PAINEL_NOTA);
    expect(limitarLarguraPainelNota(333.4)).toBe(333);
    expect(limitarLarguraPainelNota(Number.NaN)).toBe(LARGURA_PADRAO_PAINEL_NOTA);
  });

  it("grava e lê do localStorage", () => {
    const dados = armazenamentoFalso();
    expect(lerLarguraPainelNota()).toBe(LARGURA_PADRAO_PAINEL_NOTA);
    gravarLarguraPainelNota(400);
    expect(dados[CHAVE_LARGURA_PAINEL_NOTA]).toBe("400");
    expect(lerLarguraPainelNota()).toBe(400);
  });

  it("valor salvo corrompido volta ao padrão", () => {
    armazenamentoFalso({ [CHAVE_LARGURA_PAINEL_NOTA]: "abc" });
    expect(lerLarguraPainelNota()).toBe(LARGURA_PADRAO_PAINEL_NOTA);
  });

  it("armazenamento indisponível não lança", () => {
    vi.stubGlobal("window", {
      localStorage: {
        getItem: () => {
          throw new Error("bloqueado");
        },
        setItem: () => {
          throw new Error("bloqueado");
        },
      },
    });
    expect(lerLarguraPainelNota()).toBe(LARGURA_PADRAO_PAINEL_NOTA);
    expect(() => gravarLarguraPainelNota(300)).not.toThrow();
  });
});
