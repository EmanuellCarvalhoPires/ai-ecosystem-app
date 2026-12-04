import { EditorSelection, EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import {
  alternarEnvolver,
  alternarPrefixoLinha,
  alternarTitulo,
  inserirLink,
  inserirRegua,
  inserirTabela,
  inserirWikilink,
  mapaDeAtalhos,
  type Comando,
} from "./formatacao";

/** Aplica o comando a um documento com a seleção dada e devolve o resultado. */
function aplicar(doc: string, anchor: number, head: number, comando: Comando) {
  let estado = EditorState.create({
    doc,
    selection: EditorSelection.single(anchor, head),
  });
  const aplicou = comando({
    state: estado,
    dispatch: (tr) => {
      estado = tr.state;
    },
  });
  const faixa = estado.selection.main;
  return {
    aplicou,
    doc: estado.doc.toString(),
    de: faixa.from,
    ate: faixa.to,
    selecionado: estado.sliceDoc(faixa.from, faixa.to),
  };
}

describe("formatação", () => {
  it("negrito envolve a seleção", () => {
    const r = aplicar("um texto aqui", 3, 8, alternarEnvolver("**"));
    expect(r.aplicou).toBe(true);
    expect(r.doc).toBe("um **texto** aqui");
    expect(r.selecionado).toBe("texto");
  });

  it("negrito sem seleção insere marcadores e põe o cursor no meio", () => {
    const r = aplicar("ab", 1, 1, alternarEnvolver("**"));
    expect(r.doc).toBe("a****b");
    expect(r.de).toBe(3);
    expect(r.ate).toBe(3);
    // Repetir com o cursor no meio remove os dois marcadores.
    const volta = aplicar("a****b", 3, 3, alternarEnvolver("**"));
    expect(volta.doc).toBe("ab");
    expect(volta.de).toBe(1);
  });

  it("negrito sobre texto já em negrito remove os marcadores", () => {
    const r = aplicar("**texto**", 0, 9, alternarEnvolver("**"));
    expect(r.doc).toBe("texto");
    expect(r.selecionado).toBe("texto");
  });

  it("negrito com marcadores fora da seleção também remove", () => {
    const r = aplicar("um **texto** aqui", 5, 10, alternarEnvolver("**"));
    expect(r.doc).toBe("um texto aqui");
    expect(r.selecionado).toBe("texto");
  });

  it("itálico não confunde com negrito", () => {
    // Negrito puro: o itálico envolve por cima.
    const a = aplicar("**a**", 2, 3, alternarEnvolver("*"));
    expect(a.doc).toBe("***a***");
    expect(a.selecionado).toBe("a");
    // Itálico e negrito juntos: remover o itálico deixa o negrito.
    const b = aplicar("***a***", 3, 4, alternarEnvolver("*"));
    expect(b.doc).toBe("**a**");
    expect(b.selecionado).toBe("a");
    // Itálico simples sai normalmente.
    const c = aplicar("*a*", 1, 2, alternarEnvolver("*"));
    expect(c.doc).toBe("a");
    // Itálico por dentro da seleção.
    const d = aplicar("*a*", 0, 3, alternarEnvolver("*"));
    expect(d.doc).toBe("a");
    // Negrito sobre itálico e negrito: remove só o negrito.
    const e = aplicar("***a***", 3, 4, alternarEnvolver("**"));
    expect(e.doc).toBe("*a*");
  });

  it("tachado, destaque e código usam os marcadores certos", () => {
    expect(aplicar("x", 0, 1, alternarEnvolver("~~")).doc).toBe("~~x~~");
    expect(aplicar("x", 0, 1, alternarEnvolver("==")).doc).toBe("==x==");
    expect(aplicar("x", 0, 1, alternarEnvolver("`")).doc).toBe("`x`");
    expect(aplicar("~~x~~", 2, 3, alternarEnvolver("~~")).doc).toBe("x");
    expect(aplicar("==x==", 0, 5, alternarEnvolver("==")).doc).toBe("x");
    expect(aplicar("`x`", 1, 2, alternarEnvolver("`")).doc).toBe("x");
  });

  it("título troca o nível e o mesmo nível remove", () => {
    expect(aplicar("texto", 0, 0, alternarTitulo(1)).doc).toBe("# texto");
    expect(aplicar("# texto", 3, 3, alternarTitulo(2)).doc).toBe("## texto");
    expect(aplicar("## texto", 3, 3, alternarTitulo(2)).doc).toBe("texto");
    expect(aplicar("### texto", 0, 0, alternarTitulo(0)).doc).toBe("texto");
    expect(aplicar("texto", 0, 0, alternarTitulo(0)).doc).toBe("texto");
  });

  it("título em várias linhas", () => {
    const r = aplicar("a\nb\n## c", 0, 7, alternarTitulo(3));
    expect(r.doc).toBe("### a\n### b\n### c");
    const volta = aplicar(r.doc, 0, r.doc.length, alternarTitulo(3));
    expect(volta.doc).toBe("a\nb\nc");
  });

  it("lista alterna o prefixo nas linhas selecionadas", () => {
    const r = aplicar("a\n  b\nc", 0, 7, alternarPrefixoLinha("ul"));
    expect(r.doc).toBe("- a\n  - b\n- c");
    const volta = aplicar(r.doc, 0, r.doc.length, alternarPrefixoLinha("ul"));
    expect(volta.doc).toBe("a\n  b\nc");
    // Linhas vazias são ignoradas.
    const vazia = aplicar("a\n\nb", 0, 4, alternarPrefixoLinha("ul"));
    expect(vazia.doc).toBe("- a\n\n- b");
    // Linha de lista numerada troca pelo marcador de lista.
    const troca = aplicar("1. a\n2. b", 0, 9, alternarPrefixoLinha("ul"));
    expect(troca.doc).toBe("- a\n- b");
  });

  it("lista numerada numera a partir de 1", () => {
    const r = aplicar("a\n\nb\nc", 0, 6, alternarPrefixoLinha("ol"));
    expect(r.doc).toBe("1. a\n\n2. b\n3. c");
    const volta = aplicar(r.doc, 0, r.doc.length, alternarPrefixoLinha("ol"));
    expect(volta.doc).toBe("a\n\nb\nc");
  });

  it("tarefa alterna entre lista e tarefa", () => {
    const r = aplicar("- a\n- b", 0, 7, alternarPrefixoLinha("tarefa"));
    expect(r.doc).toBe("- [ ] a\n- [ ] b");
    const volta = aplicar(r.doc, 0, r.doc.length, alternarPrefixoLinha("tarefa"));
    expect(volta.doc).toBe("a\nb");
    // Lista comum não é tarefa, e tarefa não conta como lista comum.
    const paraLista = aplicar("- [x] a", 0, 0, alternarPrefixoLinha("ul"));
    expect(paraLista.doc).toBe("- a");
  });

  it("citação alterna o prefixo", () => {
    const r = aplicar("a\nb", 0, 3, alternarPrefixoLinha("citacao"));
    expect(r.doc).toBe("> a\n> b");
    const volta = aplicar(r.doc, 0, r.doc.length, alternarPrefixoLinha("citacao"));
    expect(volta.doc).toBe("a\nb");
  });

  it("link envolve a seleção e seleciona a url", () => {
    const r = aplicar("veja texto aqui", 5, 10, inserirLink);
    expect(r.doc).toBe("veja [texto](url) aqui");
    expect(r.selecionado).toBe("url");
    const vazio = aplicar("ab", 1, 1, inserirLink);
    expect(vazio.doc).toBe("a[](url)b");
    expect(vazio.de).toBe(2);
    expect(vazio.ate).toBe(2);
  });

  it("wikilink envolve a seleção ou insere colchetes vazios", () => {
    const r = aplicar("veja Nota aqui", 5, 9, inserirWikilink);
    expect(r.doc).toBe("veja [[Nota]] aqui");
    expect(r.selecionado).toBe("Nota");
    const vazio = aplicar("ab", 1, 1, inserirWikilink);
    expect(vazio.doc).toBe("a[[]]b");
    expect(vazio.de).toBe(3);
  });

  it("régua insere linha horizontal em linha própria", () => {
    const r = aplicar("texto\nfim", 2, 2, inserirRegua);
    expect(r.doc).toBe("texto\n\n---\n\nfim");
    expect(r.de).toBe(11);
    const vazia = aplicar("a\n\nb", 2, 2, inserirRegua);
    expect(vazia.doc).toBe("a\n\n---\n\nb");
    expect(vazia.de).toBe(7);
  });

  it("régua depois de texto deixa linha em branco antes do traço", () => {
    // Linha com texto no meio do documento.
    const meio = aplicar("um\ntexto\nfim", 5, 5, inserirRegua);
    expect(meio.doc).toBe("um\ntexto\n\n---\n\nfim");
    expect(meio.de).toBe(meio.doc.indexOf("fim") - 1);
    // A linha seguinte já em branco é reaproveitada.
    const seguinteVazia = aplicar("texto\n\nfim", 2, 2, inserirRegua);
    expect(seguinteVazia.doc).toBe("texto\n\n---\n\nfim");
    expect(seguinteVazia.de).toBe(11);
    // Nunca fica "texto\n---" (título Setext).
    expect(meio.doc).not.toMatch(/[^\n]\n---/);
  });

  it("régua em linha vazia não duplica linhas em branco", () => {
    // Linha vazia entre parágrafos: abre uma em branco acima.
    const entre = aplicar("a\n\nb", 2, 2, inserirRegua);
    expect(entre.doc).toBe("a\n\n---\n\nb");
    // Linha vazia com linha em branco já acima.
    const comBranco = aplicar("a\n\n\nb", 3, 3, inserirRegua);
    expect(comBranco.doc).toBe("a\n\n---\n\nb");
    expect(comBranco.de).toBe(comBranco.doc.indexOf("b") - 1);
    // Linha vazia no começo do documento.
    const inicio = aplicar("\nb", 0, 0, inserirRegua);
    expect(inicio.doc).toBe("---\n\nb");
    expect(inicio.de).toBe(4);
    // Linha vazia com linha em branco já abaixo.
    const abaixo = aplicar("a\n\n\nb", 2, 2, inserirRegua);
    expect(abaixo.doc).toBe("a\n\n---\n\nb");
    expect(abaixo.de).toBe(7);
  });

  it("inserir tabela em linha vazia", () => {
    const tabela = "| Coluna 1 | Coluna 2 |\n| --- | --- |\n|  |  |";
    // Linha vazia entre parágrafos: abre a linha em branco acima e abaixo.
    const entre = aplicar("a\n\nb", 2, 2, inserirTabela(1, 2));
    expect(entre.doc).toBe(`a\n\n${tabela}\n\nb`);
    expect(entre.de).toBe(entre.doc.indexOf("Coluna 1"));
    expect(entre.ate).toBe(entre.de);
    // Documento vazio: a tabela ocupa a linha e sobra uma linha depois dela.
    const vazio = aplicar("", 0, 0, inserirTabela(1, 2));
    expect(vazio.doc).toBe(`${tabela}\n`);
    expect(vazio.de).toBe(2);
    // Linhas em branco já existentes são reaproveitadas.
    const cercada = aplicar("a\n\n\n\nb", 3, 3, inserirTabela(1, 2));
    expect(cercada.doc).toBe(`a\n\n${tabela}\n\nb`);
    // Padrão: duas linhas e três colunas.
    const padrao = aplicar("", 0, 0, inserirTabela());
    expect(padrao.doc).toBe(
      "| Coluna 1 | Coluna 2 | Coluna 3 |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |\n",
    );
  });

  it("inserir tabela depois de texto deixa linha em branco antes", () => {
    const tabela = "| Coluna 1 | Coluna 2 |\n| --- | --- |\n|  |  |";
    // Linha com texto no meio do documento: a tabela vai para depois dela.
    const meio = aplicar("um texto\nfim", 3, 3, inserirTabela(1, 2));
    expect(meio.doc).toBe(`um texto\n\n${tabela}\n\nfim`);
    expect(meio.de).toBe(meio.doc.indexOf("Coluna 1"));
    // Seguinte já em branco: não duplica.
    const seguinteVazia = aplicar("texto\n\nfim", 0, 0, inserirTabela(1, 2));
    expect(seguinteVazia.doc).toBe(`texto\n\n${tabela}\n\nfim`);
    // Fim do documento.
    const fim = aplicar("texto", 5, 5, inserirTabela(1, 2));
    expect(fim.doc).toBe(`texto\n\n${tabela}\n`);
    expect(fim.de).toBe(fim.doc.indexOf("Coluna 1"));
    // A tabela nunca fica colada no texto de cima.
    expect(meio.doc).not.toMatch(/[^\n]\n\| Coluna/);
  });

  it("régua no fim do documento sem quebra final", () => {
    const r = aplicar("texto", 5, 5, inserirRegua);
    expect(r.doc).toBe("texto\n\n---\n\n");
    expect(r.de).toBe(r.doc.length);
    // Linha vazia no fim (documento termina em "\n").
    const vazia = aplicar("texto\n", 6, 6, inserirRegua);
    expect(vazia.doc).toBe("texto\n\n---\n");
    expect(vazia.de).toBe(vazia.doc.length);
  });
});

describe("mapa de atalhos", () => {
  it("não reserva Mod-e e todos impedem o comportamento padrão", () => {
    expect(mapaDeAtalhos.some((b) => b.key === "Mod-e")).toBe(false);
    expect(mapaDeAtalhos.every((b) => b.preventDefault === true)).toBe(true);
    expect(mapaDeAtalhos.map((b) => b.key)).toContain("Mod-Shift-.");
  });
});
