import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  dispensarNovidades,
  formatarMegabytes,
  lerNovidadesPendentes,
  registrarNovidadesParaProximoInicio,
  versaoEhMaior,
} from "./atualizacaoOficial";

describe("atualizacaoOficial", () => {
  const memoria = new Map<string, string>();

  beforeEach(() => {
    memoria.clear();
    vi.stubGlobal("localStorage", {
      getItem: (chave: string) => memoria.get(chave) ?? null,
      setItem: (chave: string, valor: string) => {
        memoria.set(chave, valor);
      },
      removeItem: (chave: string) => {
        memoria.delete(chave);
      },
      clear: () => memoria.clear(),
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("compara versões semver corretamente", () => {
    expect(versaoEhMaior("0.2.1", "0.2.0")).toBe(true);
    expect(versaoEhMaior("v0.3.0", "0.2.9")).toBe(true);
    expect(versaoEhMaior("1.0.0", "0.9.9")).toBe(true);
    expect(versaoEhMaior("0.2.0", "0.2.0")).toBe(false);
    expect(versaoEhMaior("0.1.9", "0.2.0")).toBe(false);
  });

  it("formata megabytes com clareza", () => {
    expect(formatarMegabytes(5 * 1024 * 1024)).toBe("5.00 MB");
    expect(formatarMegabytes(12.5 * 1024 * 1024)).toBe("12.5 MB");
  });

  it("exibe novidades apenas quando a versão atual bate e limpa ao dispensar", () => {
    registrarNovidadesParaProximoInicio("0.3.0", "- Novo auto-update");
    expect(lerNovidadesPendentes("0.2.0")).toBeNull();
    expect(lerNovidadesPendentes("0.3.0")).toEqual({
      versao: "0.3.0",
      notas: "- Novo auto-update",
    });
    dispensarNovidades();
    expect(lerNovidadesPendentes("0.3.0")).toBeNull();
  });
});
