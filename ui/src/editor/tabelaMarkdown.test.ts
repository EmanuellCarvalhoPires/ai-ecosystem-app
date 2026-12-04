import { describe, expect, it } from "vitest";
import {
  acrescentarColuna,
  alinhamentoDaCelula,
  analisarTabela,
  converterSimples,
  gerarTabela,
  linhaVazia,
  normalizarCelula,
  substituirCelula,
} from "./tabelaMarkdown";

describe("tabela markdown", () => {
  it("analisa tabela simples com cabeçalho e linhas", () => {
    const tabela = analisarTabela("| Nome | Idade |\n| --- | --- |\n| Ana | 30 |\n|  Beto  | 41 |");
    expect(tabela).toEqual({
      cabecalho: ["Nome", "Idade"],
      alinhamentos: [null, null],
      linhas: [
        ["Ana", "30"],
        ["Beto", "41"],
      ],
      colunas: 2,
    });
    // Só cabeçalho e separador: corpo vazio.
    expect(analisarTabela("| a |\n| - |")?.linhas).toEqual([]);
  });

  it("reconhece alinhamentos pela linha separadora", () => {
    const tabela = analisarTabela("| a | b | c | d |\n| :--- | ---: | :-: |  ---  |\n| 1 | 2 | 3 | 4 |");
    expect(tabela?.alinhamentos).toEqual(["esquerda", "direita", "centro", null]);
    if (!tabela) return;
    expect([0, 1, 2, 3].map((i) => alinhamentoDaCelula(tabela, i))).toEqual([
      "left",
      "right",
      "center",
      null,
    ]);
    // Coluna além do separador fica sem alinhamento.
    expect(analisarTabela("| a | b |\n| :-: |")?.alinhamentos).toEqual(["centro", null]);
    // Separador com espaços e um traço só.
    expect(analisarTabela("a|b\n : - : | -")).toBeNull();
    expect(analisarTabela("a|b\n :- | -: ")?.alinhamentos).toEqual(["esquerda", "direita"]);
  });

  it("barra escapada e barra dentro de crases não dividem a célula", () => {
    const tabela = analisarTabela(
      "| a | b |\n| - | - |\n| x \\| y | `c | d` |\n| [[Nota\\|apelido]] | ``e | ` f`` |",
    );
    expect(tabela?.linhas).toEqual([
      ["x \\| y", "`c | d`"],
      ["[[Nota\\|apelido]]", "``e | ` f``"],
    ]);
    // Crase sem fechamento não protege a barra.
    expect(analisarTabela("| a | b |\n| - | - |\n| `x | y |")?.linhas).toEqual([["`x", "y"]]);
  });

  it("linhas curtas são completadas e células extras ignoradas", () => {
    const tabela = analisarTabela("| a | b | c |\n| - | - | - |\n| 1 |\n| 1 | 2 | 3 | 4 | 5 |\n|");
    expect(tabela?.colunas).toBe(3);
    expect(tabela?.linhas).toEqual([
      ["1", "", ""],
      ["1", "2", "3"],
      ["", "", ""],
    ]);
    // Separador com colunas a mais também é cortado.
    expect(analisarTabela("| a |\n| - | :-: |")?.alinhamentos).toEqual([null]);
  });

  it("tabela sem separador válido devolve null", () => {
    expect(analisarTabela("| a | b |\n| x | y |")).toBeNull();
    expect(analisarTabela("| a | b |\n| --- | -x- |")).toBeNull();
    expect(analisarTabela("| a | b |\n|  |  |")).toBeNull();
    expect(analisarTabela("| a | b |")).toBeNull();
    expect(analisarTabela("")).toBeNull();
    // Cabeçalho sem nenhuma coluna.
    expect(analisarTabela("|\n| - |")).toBeNull();
  });

  it("tabela sem barras nas pontas é aceita", () => {
    expect(analisarTabela("a | b\n--- | :---:\n1 | 2")).toEqual({
      cabecalho: ["a", "b"],
      alinhamentos: [null, "centro"],
      linhas: [["1", "2"]],
      colunas: 2,
    });
    // Só uma das pontas com barra.
    expect(analisarTabela("| a | b\n- | -\n1 | 2 |")?.linhas).toEqual([["1", "2"]]);
  });

  it("gerar tabela devolve texto e cursor na primeira célula", () => {
    const gerada = gerarTabela(2, 3);
    expect(gerada.texto).toBe(
      [
        "| Coluna 1 | Coluna 2 | Coluna 3 |",
        "| --- | --- | --- |",
        "|  |  |  |",
        "|  |  |  |",
      ].join("\n"),
    );
    expect(gerada.texto.slice(gerada.cursor).startsWith("Coluna 1")).toBe(true);
    // A tabela gerada é válida e vazia no corpo.
    const analisada = analisarTabela(gerada.texto);
    expect(analisada?.cabecalho).toEqual(["Coluna 1", "Coluna 2", "Coluna 3"]);
    expect(analisada?.linhas).toEqual([
      ["", "", ""],
      ["", "", ""],
    ]);
    // Valores inválidos viram o mínimo (uma coluna, nenhuma linha).
    expect(gerarTabela(0, 0).texto).toBe("| Coluna 1 |\n| --- |");
  });

  it("inline simples reconhece negrito, itálico, código, link e wikilink", () => {
    expect(
      converterSimples("**n** *i* ~~t~~ `a | b` [site](https://x.com) [[Nota#Seção|apelido]] [[Outra]]"),
    ).toEqual([
      { tipo: "negrito", texto: "n" },
      { tipo: "texto", texto: " " },
      { tipo: "italico", texto: "i" },
      { tipo: "texto", texto: " " },
      { tipo: "tachado", texto: "t" },
      { tipo: "texto", texto: " " },
      { tipo: "codigo", texto: "a | b" },
      { tipo: "texto", texto: " " },
      { tipo: "link", texto: "site", destino: "https://x.com" },
      { tipo: "texto", texto: " " },
      { tipo: "wikilink", texto: "apelido", destino: "Nota#Seção" },
      { tipo: "texto", texto: " " },
      { tipo: "wikilink", texto: "Outra", destino: "Outra" },
    ]);
    // Apelido com barra escapada (forma usada dentro de tabelas) e código com "\|".
    expect(converterSimples("[[Nota\\|ap]] `x \\| y`")).toEqual([
      { tipo: "wikilink", texto: "ap", destino: "Nota" },
      { tipo: "texto", texto: " " },
      { tipo: "codigo", texto: "x | y" },
    ]);
  });

  it("inline simples deixa o restante como texto", () => {
    expect(converterSimples("a <b>x</b> ==y== 1 * 2 \\| fim")).toEqual([
      { tipo: "texto", texto: "a <b>x</b> ==y== 1 * 2 | fim" },
    ]);
    // Marcas sem fechamento ou com espaço nas pontas ficam como estão.
    expect(converterSimples("**aberto e ` solto e [x](y")).toEqual([
      { tipo: "texto", texto: "**aberto e ` solto e [x](y" },
    ]);
    expect(converterSimples("* nada *")).toEqual([{ tipo: "texto", texto: "* nada *" }]);
    expect(converterSimples("\\*literal\\*")).toEqual([{ tipo: "texto", texto: "*literal*" }]);
    expect(converterSimples("")).toEqual([]);
  });
});

describe("acrescentar coluna", () => {
  it("põe a coluna nova no cabeçalho, no separador e em cada linha", () => {
    const novas = acrescentarColuna(["| A | B |", "| --- | :-: |", "| 1 | 2 |", "| 3 |"], 2);
    expect(novas).toEqual(["| A | B | Coluna 3 |", "| --- | :-: | --- |", "| 1 | 2 |  |", "| 3 |  |  |"]);
    // O resultado continua sendo uma tabela válida com uma coluna a mais.
    expect(analisarTabela(novas.join("\n"))?.colunas).toBe(3);
  });
});

describe("edição de células", () => {
  it("normalizarCelula escapa barras e tira quebras de linha", () => {
    expect(normalizarCelula("a|b")).toBe("a\\|b");
    expect(normalizarCelula("a\\|b")).toBe("a\\|b");
    expect(normalizarCelula("`a|b` | c")).toBe("`a|b` \\| c");
    expect(normalizarCelula("linha 1\nlinha 2")).toBe("linha 1 linha 2");
    expect(normalizarCelula("[[nota\\|apelido]]")).toBe("[[nota\\|apelido]]");
  });

  it("substituirCelula troca só a célula e regrava a linha", () => {
    expect(substituirCelula("| a | b |", 1, " novo ", 2)).toBe("| a | novo |");
    expect(substituirCelula("|a|b|", 0, "", 2)).toBe("|  | b |");
    // Linha curta é completada; célula com barra é escapada.
    expect(substituirCelula("| a |", 2, "x|y", 3)).toBe("| a |  | x\\|y |");
    // O resultado volta a ser lido com as mesmas células.
    const tabela = analisarTabela(`| h1 | h2 |\n| --- | --- |\n${substituirCelula("| a | b |", 1, "x|y", 2)}`);
    expect(tabela?.linhas).toEqual([["a", "x\\|y"]]);
  });

  it("linhaVazia tem uma célula vazia por coluna", () => {
    expect(linhaVazia(3)).toBe("|  |  |  |");
    expect(analisarTabela(`| a | b |\n| - | - |\n${linhaVazia(2)}`)?.linhas).toEqual([["", ""]]);
  });
});
