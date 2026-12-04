import { describe, expect, it } from "vitest";
import {
  criarGrupo,
  criarNoArquivo,
  criarNoTexto,
  definirCor,
  editarRotulo,
  excluir,
  idsNoRetangulo,
  ligar,
  moverNos,
  novoId,
  posicaoLivre,
  redimensionarNo,
} from "./edicaoCanvas";
import type { Canvas, LigacaoCanvas, NoCanvas } from "./modeloCanvas";

/** Nó de teste com o mínimo preenchido. */
function no(id: string, x: number, y: number, largura = 100, altura = 50, tipo = "text"): NoCanvas {
  return {
    id,
    tipo,
    x,
    y,
    largura,
    altura,
    cor: null,
    texto: null,
    arquivo: null,
    subcaminho: null,
    url: null,
    rotulo: null,
    recolhido: false,
    alinhamento: null,
    forma: null,
  };
}

/** Ligação de teste entre dois nós. */
function ligacao(id: string, de: string, para: string): LigacaoCanvas {
  return {
    id,
    de,
    ladoDe: "right",
    para,
    ladoPara: "left",
    flutuanteDe: false,
    flutuantePara: false,
    pontaDe: "none",
    pontaPara: "arrow",
    cor: null,
    rotulo: null,
  };
}

function canvas(nos: NoCanvas[], ligacoes: LigacaoCanvas[] = [], noInicial: string | null = null): Canvas {
  return { nos, ligacoes, noInicial };
}

function achar(c: Canvas, id: string): NoCanvas {
  const n = c.nos.find((x) => x.id === id);
  if (!n) throw new Error(`nó ${id} não existe`);
  return n;
}

describe("edicaoCanvas", () => {
  it("id novo tem 16 hexadecimais", () => {
    expect(novoId()).toMatch(/^[0-9a-f]{16}$/);
    let i = 0;
    const sequencia = [0, 0.99999, 0.5, 0.0625];
    const id = novoId(() => sequencia[i++ % sequencia.length]);
    expect(id).toMatch(/^[0-9a-f]{16}$/);
    expect(id.slice(0, 4)).toBe("0f81");
    expect(novoId(() => 1)).toBe("ffffffffffffffff");
  });

  it("mover grupo leva os filhos", () => {
    const c = canvas([
      no("g", 0, 0, 500, 400, "group"),
      no("g2", 20, 20, 200, 200, "group"),
      no("a", 40, 40),
      no("b", 300, 100),
      no("fora", 600, 0),
    ]);
    // "a" também está nos ids: não pode andar duas vezes.
    const m = moverNos(c, ["g", "a"], 10, -5);
    expect(achar(m, "g")).toMatchObject({ x: 10, y: -5 });
    expect(achar(m, "g2")).toMatchObject({ x: 30, y: 15 });
    expect(achar(m, "a")).toMatchObject({ x: 50, y: 35 });
    expect(achar(m, "b")).toMatchObject({ x: 310, y: 95 });
    expect(achar(m, "fora")).toBe(achar(c, "fora"));
  });

  it("mover filho sozinho não move o grupo", () => {
    const c = canvas([no("g", 0, 0, 500, 400, "group"), no("a", 40, 40)]);
    const m = moverNos(c, ["a"], 30, 30);
    expect(achar(m, "a")).toMatchObject({ x: 70, y: 70 });
    expect(achar(m, "g")).toBe(achar(c, "g"));
  });

  it("redimensionar respeita o mínimo", () => {
    const c = canvas([no("a", 0, 0, 100, 60)]);
    expect(achar(redimensionarNo(c, "a", "se", -500, -500), "a")).toMatchObject({
      x: 0,
      y: 0,
      largura: 50,
      altura: 30,
    });
    expect(achar(redimensionarNo(c, "a", "e", 40, 999), "a")).toMatchObject({ largura: 140, altura: 60 });
    expect(achar(redimensionarNo(c, "a", "s", 999, 15), "a")).toMatchObject({ largura: 100, altura: 75 });
  });

  it("redimensionar pelo canto noroeste mantém a borda oposta", () => {
    const c = canvas([no("a", 100, 100, 200, 100)]);
    const maior = achar(redimensionarNo(c, "a", "nw", -20, -10), "a");
    expect(maior).toMatchObject({ x: 80, y: 90, largura: 220, altura: 110 });
    const minimo = achar(redimensionarNo(c, "a", "nw", 1000, 1000), "a");
    expect(minimo).toMatchObject({ x: 250, y: 170, largura: 50, altura: 30 });
    expect(minimo.x + minimo.largura).toBe(300);
    expect(minimo.y + minimo.altura).toBe(200);
  });

  it("criar cartão de texto no ponto", () => {
    const c = canvas([no("a", 0, 0)]);
    const m = criarNoTexto(c, 500, 300, "novo");
    expect(m.nos).toHaveLength(2);
    const n = achar(m, "novo");
    expect(n).toMatchObject({ tipo: "text", texto: "", largura: 250, altura: 60, x: 375, y: 270 });
    expect(n.x + n.largura / 2).toBe(500);
    expect(n.y + n.altura / 2).toBe(300);
    const arquivo = achar(criarNoArquivo(c, 0, 0, "Pasta/Nota.md", "arq"), "arq");
    expect(arquivo).toMatchObject({ tipo: "file", arquivo: "Pasta/Nota.md", largura: 400, altura: 400, x: -200, y: -200 });
  });

  it("criar grupo envolve os nós e fica atrás", () => {
    const c = canvas([no("a", 0, 0, 100, 50), no("b", 200, 100, 100, 50), no("c", 900, 900)]);
    const m = criarGrupo(c, ["a", "b"], "g");
    expect(m).not.toBeNull();
    if (m === null) return;
    expect(m.nos[0]).toMatchObject({
      id: "g",
      tipo: "group",
      rotulo: "Grupo",
      x: -20,
      y: -20,
      largura: 340,
      altura: 190,
    });
    expect(m.nos.slice(1).map((n) => n.id)).toEqual(["a", "b", "c"]);
    expect(criarGrupo(c, [], "g")).toBeNull();
  });

  it("ligar a si mesmo não muda nada", () => {
    const c = canvas([no("a", 0, 0), no("b", 300, 0)]);
    expect(ligar(c, "a", "right", "a", "left", "l")).toBe(c);
    expect(ligar(c, "a", "right", "zz", "left", "l")).toBe(c);
    const m = ligar(c, "a", "right", "b", "left", "l");
    expect(m.ligacoes).toEqual([
      {
        id: "l",
        de: "a",
        ladoDe: "right",
        para: "b",
        ladoPara: "left",
        flutuanteDe: false,
        flutuantePara: false,
        pontaDe: "none",
        pontaPara: "arrow",
        cor: null,
        rotulo: null,
      },
    ]);
  });

  it("excluir nó leva as ligações dele", () => {
    const c = canvas(
      [no("a", 0, 0), no("b", 300, 0), no("c", 600, 0)],
      [ligacao("ab", "a", "b"), ligacao("bc", "b", "c"), ligacao("ca", "c", "a")],
      "b",
    );
    const m = excluir(c, ["b", "ca"]);
    expect(m.nos.map((n) => n.id)).toEqual(["a", "c"]);
    expect(m.ligacoes).toEqual([]);
    expect(m.noInicial).toBeNull();
    expect(excluir(c, ["inexistente"])).toBe(c);
    expect(excluir(c, ["c"]).noInicial).toBe("b");
  });

  it("cor vale para nós e ligações", () => {
    const c = canvas([no("a", 0, 0), no("b", 300, 0)], [ligacao("ab", "a", "b")]);
    const m = definirCor(c, ["a", "ab"], "4");
    expect(achar(m, "a").cor).toBe("4");
    expect(achar(m, "b").cor).toBeNull();
    expect(m.ligacoes[0].cor).toBe("4");
    const sem = definirCor(m, ["a", "ab"], null);
    expect(achar(sem, "a").cor).toBeNull();
    expect(sem.ligacoes[0].cor).toBeNull();
  });

  it("rótulo vazio vira nulo", () => {
    const g = { ...no("g", 0, 0, 400, 400, "group"), rotulo: "Grupo" };
    const c = canvas([g, no("a", 10, 10)], [{ ...ligacao("l", "g", "a"), rotulo: "liga" }]);
    expect(achar(editarRotulo(c, "g", ""), "g").rotulo).toBeNull();
    expect(achar(editarRotulo(c, "g", "Ideias"), "g").rotulo).toBe("Ideias");
    expect(editarRotulo(c, "l", "").ligacoes[0].rotulo).toBeNull();
    // Nó que não é grupo não tem rótulo editável.
    expect(editarRotulo(c, "a", "x")).toBe(c);
  });

  it("seleção por retângulo pega só nós inteiros", () => {
    const c = canvas([no("dentro", 10, 10, 50, 50), no("metade", 80, 10, 50, 50), no("longe", 500, 500)]);
    expect(idsNoRetangulo(c, { x: 0, y: 0, largura: 100, altura: 100 })).toEqual(["dentro"]);
    expect(idsNoRetangulo(c, { x: 100, y: 100, largura: -100, altura: -100 })).toEqual(["dentro"]);
  });

  it("coordenadas são inteiras", () => {
    const c = canvas([no("a", 0, 0, 100, 60), no("b", 300, 0)]);
    const movido = moverNos(c, ["a"], 10.4, 7.6);
    expect(achar(movido, "a")).toMatchObject({ x: 10, y: 8 });
    const r = achar(redimensionarNo(c, "a", "nw", 3.3, -2.7), "a");
    for (const v of [r.x, r.y, r.largura, r.altura]) expect(Number.isInteger(v)).toBe(true);
    const t = achar(criarNoTexto(c, 10.3, 20.7, "t"), "t");
    expect(Number.isInteger(t.x) && Number.isInteger(t.y)).toBe(true);
    const g = criarGrupo(canvas([no("x", 0.5, 0.5, 10.2, 10.2)]), ["x"], "g");
    const grupo = g?.nos[0];
    expect(grupo).toBeDefined();
    if (grupo) {
      for (const v of [grupo.x, grupo.y, grupo.largura, grupo.altura]) expect(Number.isInteger(v)).toBe(true);
    }
  });

  it("posicaoLivre evita sobrepor cartões e ignora grupos", () => {
    const c = canvas([
      no("grupo", -500, -500, 1000, 1000, "group"),
      no("existente", -125, -30, 250, 60),
    ]);
    const p = posicaoLivre(c, 0, 0, 250, 60);
    expect(p).not.toEqual({ x: 0, y: 0 });
    expect(p.x).toBeGreaterThan(0);
    expect(p.y).toBeGreaterThan(0);

    const livre = posicaoLivre(canvas([no("grupo", -500, -500, 1000, 1000, "group")]), 0, 0, 250, 60);
    expect(livre).toEqual({ x: 0, y: 0 });
  });
});
