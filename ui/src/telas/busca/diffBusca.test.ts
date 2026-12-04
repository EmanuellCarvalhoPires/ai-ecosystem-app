import { describe, expect, it } from "vitest";
import { contarMudancas, diffLinhas, recortarDiff } from "./diffBusca";

describe("diffLinhas", () => {
  it("texto igual: tudo igual", () => {
    expect(diffLinhas("a\nb", "a\nb").every((l) => l.tipo === "igual")).toBe(true);
  });

  it("criação (texto atual vazio): tudo adicionado", () => {
    const d = diffLinhas("", "um\ndois");
    expect(d).toEqual([
      { tipo: "adicionada", texto: "um" },
      { tipo: "adicionada", texto: "dois" },
    ]);
  });

  it("troca de uma linha no meio", () => {
    const d = diffLinhas("a\nb\nc", "a\nB\nc");
    expect(d.map((l) => `${l.tipo[0]}:${l.texto}`)).toEqual(["i:a", "r:b", "a:B", "i:c"]);
    expect(contarMudancas(d)).toEqual({ adicionadas: 1, removidas: 1 });
  });

  it("acréscimo no fim e remoção no começo", () => {
    expect(diffLinhas("a", "a\nb").map((l) => l.tipo)).toEqual(["igual", "adicionada"]);
    expect(diffLinhas("x\na", "a").map((l) => l.tipo)).toEqual(["removida", "igual"]);
  });

  it("aceita fim de linha do Windows", () => {
    expect(diffLinhas("a\r\nb", "a\nb").every((l) => l.tipo === "igual")).toBe(true);
  });

  it("textos enormes caem em 'tudo saiu, tudo entrou' sem travar", () => {
    const a = Array.from({ length: 700 }, (_, i) => `a${i}`).join("\n");
    const b = Array.from({ length: 700 }, (_, i) => `b${i}`).join("\n");
    const d = diffLinhas(a, b);
    expect(contarMudancas(d)).toEqual({ adicionadas: 700, removidas: 700 });
  });
});

describe("recortarDiff", () => {
  it("mantém o contexto em volta da mudança e resume o resto", () => {
    const antigo = Array.from({ length: 20 }, (_, i) => `l${i}`).join("\n");
    const novo = antigo.replace("l10", "L10");
    const trechos = recortarDiff(diffLinhas(antigo, novo), 2);
    const separadores = trechos.filter((t) => t.separador === true);
    expect(separadores).toHaveLength(2);
    expect(separadores[0]).toEqual({ separador: true, ocultas: 8 });
    // 2 de contexto antes, a remoção, a adição e 2 depois.
    expect(trechos.filter((t) => t.separador !== true)).toHaveLength(6);
  });

  it("sem mudança, só um separador", () => {
    expect(recortarDiff(diffLinhas("a\nb", "a\nb"))).toEqual([{ separador: true, ocultas: 2 }]);
  });
});
