import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { criarParser } from "../editor/markdown";
import { itensDoSumario, linhaDoBloco, linhaDoTitulo, separarAlvo } from "./sumario";

/** Sumário do texto pela árvore do parser real. */
function sumario(texto: string) {
  return itensDoSumario(Text.of(texto.split("\n")), criarParser().parse(texto));
}

/** Documento do CodeMirror com o texto. */
function doc(texto: string): Text {
  return Text.of(texto.split("\n"));
}

describe("sumario", () => {
  it("sumário com títulos ATX e Setext", () => {
    const texto = [
      "# Título um",
      "",
      "Texto qualquer.",
      "",
      "Seção Setext",
      "============",
      "",
      "### Terceiro nível",
      "",
      "Outra Setext",
      "------------",
      "",
      "> ## Dentro da citação",
    ].join("\n");
    expect(sumario(texto)).toEqual([
      { nivel: 1, texto: "Título um", linha: 1 },
      { nivel: 1, texto: "Seção Setext", linha: 5 },
      { nivel: 3, texto: "Terceiro nível", linha: 8 },
      { nivel: 2, texto: "Outra Setext", linha: 10 },
      { nivel: 2, texto: "Dentro da citação", linha: 13 },
    ]);
  });

  it("sumário ignora o fecho de cerquilhas", () => {
    const texto = ["## Título fechado ##", "", "#### C# na prática", "", "# Nota#1 #"].join("\n");
    expect(sumario(texto)).toEqual([
      { nivel: 2, texto: "Título fechado", linha: 1 },
      { nivel: 4, texto: "C# na prática", linha: 3 },
      { nivel: 1, texto: "Nota#1", linha: 5 },
    ]);
  });

  it("sumário ignora título vazio", () => {
    const texto = ["#", "", "## ##", "", "## Com texto"].join("\n");
    expect(sumario(texto)).toEqual([{ nivel: 2, texto: "Com texto", linha: 5 }]);
  });

  it("linha do título exata e sem maiúsculas", () => {
    const itens = [
      { nivel: 1, texto: "Introdução", linha: 1 },
      { nivel: 2, texto: "introdução", linha: 4 },
      { nivel: 2, texto: "Métodos", linha: 9 },
    ];
    expect(linhaDoTitulo(itens, "introdução")).toBe(4);
    expect(linhaDoTitulo(itens, " Introdução ")).toBe(1);
    expect(linhaDoTitulo(itens, "MÉTODOS")).toBe(9);
  });

  it("título inexistente devolve null", () => {
    const itens = [{ nivel: 1, texto: "Introdução", linha: 1 }];
    expect(linhaDoTitulo(itens, "Conclusão")).toBeNull();
    expect(linhaDoTitulo([], "Introdução")).toBeNull();
  });

  it("linha do bloco no fim da linha", () => {
    const texto = ["Primeira linha.", "Frase importante. ^abc123  ", "Outra ^abc1234"].join("\n");
    expect(linhaDoBloco(doc(texto), "abc123")).toBe(2);
    expect(linhaDoBloco(doc(texto), "abc1234")).toBe(3);
    expect(linhaDoBloco(doc(texto), "bc123")).toBeNull();
    expect(linhaDoBloco(doc(texto), "inexistente")).toBeNull();
  });

  it("bloco sozinho aponta para a linha anterior", () => {
    const texto = ["# Título", "", "> Citação longa", "", "^citacao", "", "Fim."].join("\n");
    expect(linhaDoBloco(doc(texto), "citacao")).toBe(3);
  });

  it("separar alvo com seção, bloco e só seção", () => {
    expect(separarAlvo("Pasta/Nota#Seção")).toEqual({ nota: "Pasta/Nota", destino: { titulo: "Seção" } });
    expect(separarAlvo("Nota #^abc123")).toEqual({ nota: "Nota", destino: { bloco: "abc123" } });
    expect(separarAlvo("#Só seção")).toEqual({ nota: "", destino: { titulo: "Só seção" } });
    expect(separarAlvo("Nota#Pai#Filho")).toEqual({ nota: "Nota", destino: { titulo: "Filho" } });
    expect(separarAlvo(" Nota ")).toEqual({ nota: "Nota", destino: null });
  });
});
