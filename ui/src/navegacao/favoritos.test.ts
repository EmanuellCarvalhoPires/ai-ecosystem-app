import { describe, expect, it } from "vitest";
import type { Favorito } from "./apiNavegacao";
import { alternarFavorito, ehFavorito, moverFavorito } from "./favoritos";

const lista: Favorito[] = [
  { caminho: "a.md", titulo: null },
  { caminho: "b.md", titulo: "Bê" },
  { caminho: "c.md", titulo: null },
];

describe("favoritos", () => {
  it("alterna favorito", () => {
    const com = alternarFavorito(lista, "d.md", "Dê");
    expect(com.map((f) => f.caminho)).toEqual(["a.md", "b.md", "c.md", "d.md"]);
    expect(com[3]).toEqual({ caminho: "d.md", titulo: "Dê" });
    expect(ehFavorito(com, "d.md")).toBe(true);
    // Sem título, guarda null.
    expect(alternarFavorito([], "x.md")[0]).toEqual({ caminho: "x.md", titulo: null });
    // Alternar de novo tira; a lista original não muda.
    const sem = alternarFavorito(com, "b.md");
    expect(sem.map((f) => f.caminho)).toEqual(["a.md", "c.md", "d.md"]);
    expect(ehFavorito(sem, "b.md")).toBe(false);
    expect(lista).toHaveLength(3);
  });

  it("move favorito", () => {
    expect(moverFavorito(lista, 0, 2).map((f) => f.caminho)).toEqual(["b.md", "c.md", "a.md"]);
    expect(moverFavorito(lista, 2, 0).map((f) => f.caminho)).toEqual(["c.md", "a.md", "b.md"]);
  });

  it("mover fora do intervalo não muda", () => {
    for (const [de, para] of [
      [-1, 1],
      [0, 3],
      [5, 0],
      [1, -2],
    ] as const) {
      const resultado = moverFavorito(lista, de, para);
      expect(resultado).toEqual(lista);
      expect(resultado).not.toBe(lista);
    }
  });
});
