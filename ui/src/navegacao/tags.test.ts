import { describe, expect, it } from "vitest";
import { aninharTags, filtrarTags } from "./tags";

describe("tags", () => {
  it("aninha tags pelo separador", () => {
    const raiz = aninharTags([
      { tag: "projeto/beta", total: 2 },
      { tag: "ideia", total: 4 },
      { tag: "projeto", total: 5 },
      { tag: "projeto/alfa", total: 3 },
      { tag: "Zebra", total: 1 },
    ]);
    expect(raiz.map((n) => n.nome)).toEqual(["ideia", "projeto", "Zebra"]);
    const projeto = raiz[1];
    expect(projeto?.total).toBe(5);
    expect(projeto?.filhos.map((f) => f.tag)).toEqual(["projeto/alfa", "projeto/beta"]);
    expect(projeto?.filhos.map((f) => f.nome)).toEqual(["alfa", "beta"]);
    expect(projeto?.filhos.map((f) => f.total)).toEqual([3, 2]);
  });

  it("cria pai que não veio na lista", () => {
    const raiz = aninharTags([
      { tag: "area/saude/exercicio", total: 7 },
      { tag: "area/trabalho", total: 3 },
    ]);
    expect(raiz).toHaveLength(1);
    const area = raiz[0];
    expect(area?.tag).toBe("area");
    expect(area?.total).toBe(7);
    const saude = area?.filhos.find((f) => f.nome === "saude");
    expect(saude?.tag).toBe("area/saude");
    expect(saude?.total).toBe(7);
    expect(saude?.filhos.map((f) => f.tag)).toEqual(["area/saude/exercicio"]);
  });

  it("filtra mantendo os ancestrais", () => {
    const raiz = aninharTags([
      { tag: "area/saude/exercicio", total: 7 },
      { tag: "area/trabalho", total: 3 },
      { tag: "ideia", total: 4 },
    ]);
    const filtrada = filtrarTags(raiz, "EXERC");
    expect(filtrada.map((n) => n.tag)).toEqual(["area"]);
    expect(filtrada[0]?.filhos.map((n) => n.tag)).toEqual(["area/saude"]);
    expect(filtrada[0]?.filhos[0]?.filhos.map((n) => n.tag)).toEqual(["area/saude/exercicio"]);
    // Filtro vazio mantém tudo; filtro sem casamento esvazia.
    expect(filtrarTags(raiz, "")).toBe(raiz);
    expect(filtrarTags(raiz, "inexistente")).toEqual([]);
  });
});
