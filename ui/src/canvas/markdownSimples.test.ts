import { describe, expect, it } from "vitest";
import { blocosMarkdown } from "./markdownSimples";

describe("markdownSimples", () => {
  it("título, lista, tarefa e citação", () => {
    const blocos = blocosMarkdown("## Plano **geral**\n- um\n- [ ] dois\n- [x] três\n> citado\n> *mais*");
    expect(blocos).toEqual([
      {
        tipo: "titulo",
        nivel: 2,
        segmentos: [
          { tipo: "texto", texto: "Plano " },
          { tipo: "negrito", texto: "geral" },
        ],
      },
      {
        tipo: "lista",
        ordenada: false,
        itens: [
          { segmentos: [{ tipo: "texto", texto: "um" }], tarefa: null, nivel: 0 },
          { segmentos: [{ tipo: "texto", texto: "dois" }], tarefa: false, nivel: 0 },
          { segmentos: [{ tipo: "texto", texto: "três" }], tarefa: true, nivel: 0 },
        ],
      },
      {
        tipo: "citacao",
        blocos: [
          {
            tipo: "paragrafo",
            linhas: [[{ tipo: "texto", texto: "citado" }], [{ tipo: "italico", texto: "mais" }]],
          },
        ],
      },
    ]);
  });

  it("parágrafos separados por linha em branco", () => {
    const blocos = blocosMarkdown("linha 1\nlinha 2\n\nsegundo\n\n\n---\nfim");
    expect(blocos).toEqual([
      {
        tipo: "paragrafo",
        linhas: [[{ tipo: "texto", texto: "linha 1" }], [{ tipo: "texto", texto: "linha 2" }]],
      },
      { tipo: "paragrafo", linhas: [[{ tipo: "texto", texto: "segundo" }]] },
      { tipo: "regra" },
      { tipo: "paragrafo", linhas: [[{ tipo: "texto", texto: "fim" }]] },
    ]);
  });

  it("código cercado mantém o texto", () => {
    const blocos = blocosMarkdown("antes\n```ts\nconst a = **1**;\n\n  # não é título\n```\ndepois");
    expect(blocos).toEqual([
      { tipo: "paragrafo", linhas: [[{ tipo: "texto", texto: "antes" }]] },
      { tipo: "codigo", texto: "const a = **1**;\n\n  # não é título" },
      { tipo: "paragrafo", linhas: [[{ tipo: "texto", texto: "depois" }]] },
    ]);
    // Cerca sem fecho vai até o fim.
    expect(blocosMarkdown("```\nabc")).toEqual([{ tipo: "codigo", texto: "abc" }]);
  });

  it("lista numerada e aninhada", () => {
    const blocos = blocosMarkdown("1. primeiro\n   - filho\n\t\t- neto\n2. segundo\n- outra lista");
    expect(blocos).toEqual([
      {
        tipo: "lista",
        ordenada: true,
        itens: [
          { segmentos: [{ tipo: "texto", texto: "primeiro" }], tarefa: null, nivel: 0 },
          { segmentos: [{ tipo: "texto", texto: "filho" }], tarefa: null, nivel: 1 },
          { segmentos: [{ tipo: "texto", texto: "neto" }], tarefa: null, nivel: 2 },
          { segmentos: [{ tipo: "texto", texto: "segundo" }], tarefa: null, nivel: 0 },
        ],
      },
      {
        tipo: "lista",
        ordenada: false,
        itens: [{ segmentos: [{ tipo: "texto", texto: "outra lista" }], tarefa: null, nivel: 0 }],
      },
    ]);
  });

  it("frontmatter é ignorado", () => {
    const blocos = blocosMarkdown("---\ntitulo: X\ntags: [a]\n---\n# Corpo\ntexto");
    expect(blocos).toEqual([
      { tipo: "titulo", nivel: 1, segmentos: [{ tipo: "texto", texto: "Corpo" }] },
      { tipo: "paragrafo", linhas: [[{ tipo: "texto", texto: "texto" }]] },
    ]);
  });

  it("wikilink vira segmento wikilink", () => {
    const blocos = blocosMarkdown("Veja [[Nota alvo|a nota]] e [[Outra#Seção]].");
    expect(blocos).toHaveLength(1);
    const bloco = blocos[0];
    expect(bloco.tipo).toBe("paragrafo");
    if (bloco.tipo !== "paragrafo") return;
    const wikilinks = bloco.linhas[0].filter((s) => s.tipo === "wikilink");
    expect(wikilinks).toHaveLength(2);
    expect(wikilinks[0]).toMatchObject({ texto: "a nota", destino: "Nota alvo" });
    expect(wikilinks[1].destino).toBe("Outra#Seção");
  });
});
