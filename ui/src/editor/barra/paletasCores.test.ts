import { describe, expect, it } from "vitest";
import { validarCor } from "../htmlSeguro";
import {
  corPadraoFonte,
  corPadraoFundo,
  paletaFonte,
  paletaFundo,
  rotuloDaCor,
  type GrupoCores,
} from "./paletasCores";

const todas: [string, GrupoCores[]][] = [
  ["fonte", paletaFonte],
  ["fundo", paletaFundo],
];

describe("paletasCores", () => {
  it("toda cor das duas paletas passa em validarCor", () => {
    for (const [, paleta] of todas) {
      for (const grupo of paleta) {
        for (const linha of grupo.linhas) {
          for (const cor of linha) expect(validarCor(cor), cor).not.toBeNull();
        }
      }
    }
  });

  it("as cores padrão iniciais são válidas", () => {
    expect(validarCor(corPadraoFonte)).toBe("#2dc26b");
    expect(validarCor(corPadraoFundo)).toBe("#d3f8b6");
  });

  it("cada fileira dos grupos de tema, padrão, translúcidas e marca-texto tem 10 cores", () => {
    for (const [, paleta] of todas) {
      for (const grupo of paleta) {
        if (grupo.titulo === "Personalizadas") continue;
        for (const linha of grupo.linhas) expect(linha, grupo.titulo).toHaveLength(10);
      }
    }
    expect(paletaFonte[0].linhas).toHaveLength(6);
  });

  it("não há cor duplicada dentro de uma mesma fileira", () => {
    for (const [, paleta] of todas) {
      for (const grupo of paleta) {
        for (const linha of grupo.linhas) {
          const normalizadas = linha.map((c) => c.toLowerCase());
          expect(new Set(normalizadas).size, grupo.titulo).toBe(linha.length);
        }
      }
    }
  });

  it("as 5 personalizadas padrão existem em cada paleta", () => {
    for (const [, paleta] of todas) {
      const grupo = paleta.find((g) => g.titulo === "Personalizadas");
      expect(grupo).toBeDefined();
      expect(grupo?.linhas).toHaveLength(1);
      expect(grupo?.linhas[0]).toHaveLength(5);
    }
    expect(paletaFonte[2].linhas[0][0]).toBe("#D83931");
    expect(paletaFundo[2].linhas[0][0]).toBe("#FFB78B8C");
  });

  it("rotuloDaCor devolve o valor em minúsculas", () => {
    expect(rotuloDaCor("#D83931")).toBe("#d83931");
    expect(rotuloDaCor("RGB(255,248,143)")).toBe("rgb(255,248,143)");
  });
});
