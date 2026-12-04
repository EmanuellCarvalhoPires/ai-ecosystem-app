import { describe, expect, it } from "vitest";
import {
  agruparBlocosDocx,
  cabecalhosColunas,
  celulaEhNumerica,
  ehValorNumerico,
  larguraDaGrade,
  letraDaColuna,
  nivelDoTitulo,
  nomeDoArquivo,
  tipoMimeImagem,
} from "./grade";

describe("grade", () => {
  it("letras das colunas", () => {
    expect(letraDaColuna(0)).toBe("A");
    expect(letraDaColuna(25)).toBe("Z");
    expect(letraDaColuna(26)).toBe("AA");
    expect(letraDaColuna(27)).toBe("AB");
    expect(letraDaColuna(701)).toBe("ZZ");
    expect(letraDaColuna(702)).toBe("AAA");
    expect(cabecalhosColunas(3)).toEqual(["A", "B", "C"]);
  });

  it("cabeçalhos com 27 colunas terminam em AA", () => {
    const cabecalhos = cabecalhosColunas(27);
    expect(cabecalhos).toHaveLength(27);
    expect(cabecalhos[cabecalhos.length - 1]).toBe("AA");
    expect(cabecalhosColunas(0)).toEqual([]);
  });

  it("largura é a maior linha", () => {
    expect(larguraDaGrade([["a", "b"], ["c"]])).toBe(2);
    expect(larguraDaGrade([])).toBe(0);
    expect(larguraDaGrade([[], ["x", "y", "z"]])).toBe(3);
  });

  it("tipo mime das imagens", () => {
    expect(tipoMimeImagem("foto.JPG")).toBe("image/jpeg");
    expect(tipoMimeImagem("pasta/a.png")).toBe("image/png");
    expect(tipoMimeImagem("x.jpeg")).toBe("image/jpeg");
    expect(tipoMimeImagem("x.gif")).toBe("image/gif");
    expect(tipoMimeImagem("x.webp")).toBe("image/webp");
    expect(tipoMimeImagem("x.svg")).toBe("image/svg+xml");
    expect(tipoMimeImagem("x.bmp")).toBe("image/bmp");
    expect(tipoMimeImagem("x.tiff")).toBeNull();
    expect(tipoMimeImagem("semextensao")).toBeNull();
  });

  it("nível do título do docx", () => {
    expect(nivelDoTitulo({ titulo: 1 })).toBe(1);
    expect(nivelDoTitulo({ nivel: 2 })).toBe(2);
    expect(nivelDoTitulo({ estilo: "Heading1" })).toBe(1);
    expect(nivelDoTitulo({ estilo: "Heading 3" })).toBe(3);
    expect(nivelDoTitulo({ estilo: "Título 4" })).toBe(4);
    expect(nivelDoTitulo({ estilo: "Titulo2" })).toBe(2);
    expect(nivelDoTitulo({ estilo: "Normal" })).toBeNull();
    expect(nivelDoTitulo({ nivel: 9, estilo: null })).toBeNull();
    expect(nivelDoTitulo({})).toBeNull();
  });

  it("nome do arquivo", () => {
    expect(nomeDoArquivo("a/b/c.docx")).toBe("c.docx");
    expect(nomeDoArquivo("c.docx")).toBe("c.docx");
    expect(nomeDoArquivo("")).toBe("");
  });

  it("identifica valores numéricos e datas para alinhar à direita", () => {
    expect(ehValorNumerico("123")).toBe(true);
    expect(ehValorNumerico("1.234,50")).toBe(true);
    expect(ehValorNumerico("-R$ 9.876,54")).toBe(true);
    expect(ehValorNumerico("26%")).toBe(true);
    expect(ehValorNumerico("01/01/2026")).toBe(true);
    expect(ehValorNumerico("01/01/2026 18:00")).toBe(true);
    expect(ehValorNumerico("00123")).toBe(false);
    expect(ehValorNumerico("Projeto 1")).toBe(false);
    expect(ehValorNumerico("")).toBe(false);

    expect(celulaEhNumerica("10", 1, 2, [[], [2]], false)).toBe(true);
    expect(celulaEhNumerica("10", 1, 0, [[], [2]], false)).toBe(false);
    expect(celulaEhNumerica("10", 0, 2, [[2]], true)).toBe(false);
  });

  it("agrupa itens consecutivos de lista do docx em árvore", () => {
    const agrupados = agruparBlocosDocx([
      { tipo: "paragrafo", titulo: 1, trechos: [{ texto: "Seção" }] },
      { tipo: "paragrafo", lista: { ordenada: false, nivel: 0 }, trechos: [{ texto: "Item 1" }] },
      { tipo: "paragrafo", lista: { ordenada: false, nivel: 1 }, trechos: [{ texto: "Sub 1.1" }] },
      { tipo: "paragrafo", lista: { ordenada: true, nivel: 0 }, trechos: [{ texto: "Passo 1" }] },
      { tipo: "tabela", linhas: [] },
    ]);
    expect(agrupados.map((b) => b.tipo)).toEqual(["paragrafo", "lista", "lista", "tabela"]);
    if (agrupados[1].tipo === "lista") {
      expect(agrupados[1].lista.ordenada).toBe(false);
      expect(agrupados[1].lista.itens).toHaveLength(1);
      expect(agrupados[1].lista.itens[0].sublistas).toHaveLength(1);
    }
    if (agrupados[2].tipo === "lista") {
      expect(agrupados[2].lista.ordenada).toBe(true);
    }
  });
});
