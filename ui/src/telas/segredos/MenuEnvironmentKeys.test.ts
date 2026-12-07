import { describe, expect, it } from "vitest";
import {
  filtrarSecoesEnvironmentKeys,
  GRUPOS_ENVIRONMENT_KEYS,
  ITENS_ENVIRONMENT_KEYS,
  proximoIndiceMenuEnvKeys,
  tituloCabecalhoEnvironmentKeys,
} from "./MenuEnvironmentKeys";

describe("MenuEnvironmentKeys", () => {
  it("mantém os três grupos hierarquizados e preserva todas as seções esperadas", () => {
    expect(GRUPOS_ENVIRONMENT_KEYS.map((g) => g.rotulo)).toEqual([
      "Visão geral",
      "Cofre de variáveis",
      "Catálogo e migração",
    ]);

    const ids = ITENS_ENVIRONMENT_KEYS.map((i) => i.id);
    expect(ids).toEqual(
      expect.arrayContaining([
        "seg-estado",
        "seg-segredos",
        "seg-valores",
        "seg-agrupamentos",
        "seg-gerar-documento",
        "seg-tools",
        "seg-instancias",
        "seg-requests",
        "seg-importar",
      ]),
    );
  });

  it("filtra seções ignorando acentos e maiúsculas", () => {
    const porCatalogo = filtrarSecoesEnvironmentKeys("CATALOGO");
    expect(porCatalogo).toHaveLength(1);
    expect(porCatalogo[0]?.itens.map((i) => i.id)).toContain("seg-tools");

    const porSegredos = filtrarSecoesEnvironmentKeys("segredos");
    expect(porSegredos.flatMap((g) => g.itens.map((i) => i.id))).toContain("seg-segredos");

    expect(filtrarSecoesEnvironmentKeys("termo-inexistente-xyz")).toEqual([]);
  });

  it("retorna o título padronizado do cabeçalho por seção", () => {
    expect(tituloCabecalhoEnvironmentKeys("seg-segredos")).toBe("Environment Keys — Segredos");
    expect(tituloCabecalhoEnvironmentKeys("seg-tools")).toBe("Environment Keys — Catálogo de API");
    expect(tituloCabecalhoEnvironmentKeys("inexistente")).toBe("Environment Keys");
  });

  it("calcula navegação circular por teclado no menu", () => {
    expect(proximoIndiceMenuEnvKeys(5, 0, "ArrowDown")).toBe(1);
    expect(proximoIndiceMenuEnvKeys(5, 4, "ArrowDown")).toBe(0);
    expect(proximoIndiceMenuEnvKeys(5, 0, "ArrowUp")).toBe(4);
    expect(proximoIndiceMenuEnvKeys(5, 2, "Home")).toBe(0);
    expect(proximoIndiceMenuEnvKeys(5, 2, "End")).toBe(4);
    expect(proximoIndiceMenuEnvKeys(5, 2, "Enter")).toBeNull();
    expect(proximoIndiceMenuEnvKeys(0, 0, "ArrowDown")).toBeNull();
  });
});
