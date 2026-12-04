import { EditorSelection, EditorState, type Transaction } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import {
  ciclarListaEChecklist,
  desindentarLista,
  indentarLista,
  renumerarListaOrdenada,
  trocarLinhaParaBaixo,
  trocarLinhaParaCima,
  type Comando,
} from "./edicaoLinhas";

interface Resultado {
  texto: string;
  de: number;
  ate: number;
  retorno: boolean;
  despachou: boolean;
}

function rodar(comando: Comando, texto: string, de: number, ate = de): Resultado {
  const state = EditorState.create({
    doc: texto,
    selection: EditorSelection.single(de, ate),
  });
  let final: EditorState = state;
  let despachou = false;
  const retorno = comando({
    state,
    dispatch: (tr: Transaction) => {
      despachou = true;
      final = tr.state;
    },
  });
  const sel = final.selection.main;
  return { texto: final.doc.toString(), de: sel.from, ate: sel.to, retorno, despachou };
}

describe("indentarLista", () => {
  it("acrescenta 2 espaços nas linhas tocadas e mantém a seleção", () => {
    const r = rodar(indentarLista, "- a\n- b\n- c", 0, 7);
    expect(r.texto).toBe("  - a\n  - b\n- c");
    expect(r.de).toBe(2);
  });
  it("indenta linha que não é item de lista", () => {
    expect(rodar(indentarLista, "texto", 2).texto).toBe("  texto");
  });
  it("não conta a linha em que a seleção só encosta no começo", () => {
    expect(rodar(indentarLista, "a\nb", 0, 2).texto).toBe("  a\nb");
  });
  it("não põe espaços em linha vazia no meio de várias", () => {
    expect(rodar(indentarLista, "a\n\nb", 0, 4).texto).toBe("  a\n\n  b");
  });
});

describe("desindentarLista", () => {
  it("remove até 2 espaços do começo", () => {
    expect(rodar(desindentarLista, "    - a\n - b", 0, 12).texto).toBe("  - a\n- b");
  });
  it("remove 1 tab", () => {
    expect(rodar(desindentarLista, "\t- a", 3).texto).toBe("- a");
  });
  it("devolve true sem despachar quando não há recuo", () => {
    const r = rodar(desindentarLista, "- a", 1);
    expect(r.retorno).toBe(true);
    expect(r.despachou).toBe(false);
  });
});

describe("renumerarListaOrdenada", () => {
  it("renumera a seleção a partir do primeiro número", () => {
    expect(rodar(renumerarListaOrdenada, "1. a\n1. b\n5. c", 0, 14).texto).toBe(
      "1. a\n2. b\n3. c",
    );
  });
  it("sem seleção renumera o bloco do cursor", () => {
    const r = rodar(renumerarListaOrdenada, "1. a\n3. b\n7. c\n\nfim\n4. x", 6);
    expect(r.texto).toBe("1. a\n2. b\n3. c\n\nfim\n4. x");
  });
  it("respeita o começo diferente de 1", () => {
    expect(rodar(renumerarListaOrdenada, "3. a\n9. b", 0, 9).texto).toBe("3. a\n4. b");
  });
  it("renumera sublistas reiniciando a contagem", () => {
    const doc = "1. a\n  1. x\n  5. y\n3. b\n  7. z";
    const r = rodar(renumerarListaOrdenada, doc, 0, doc.length);
    expect(r.texto).toBe("1. a\n  1. x\n  2. y\n2. b\n  7. z");
  });
  it("mantém o delimitador de parêntese", () => {
    expect(rodar(renumerarListaOrdenada, "1) a\n4) b", 0, 9).texto).toBe("1) a\n2) b");
  });
  it("linha filha recuada não quebra o bloco", () => {
    const r = rodar(renumerarListaOrdenada, "1. a\n  texto\n4. b", 0);
    expect(r.texto).toBe("1. a\n  texto\n2. b");
  });
  it("não muda nada e não despacha quando já está em ordem", () => {
    const r = rodar(renumerarListaOrdenada, "1. a\n2. b", 0);
    expect(r.despachou).toBe(false);
  });
  it("cursor fora de lista devolve true sem mudar", () => {
    const r = rodar(renumerarListaOrdenada, "texto", 1);
    expect(r.retorno).toBe(true);
    expect(r.despachou).toBe(false);
  });
});

describe("ciclarListaEChecklist", () => {
  it("lista vira tarefa", () => {
    expect(rodar(ciclarListaEChecklist, "- a\n- b", 0, 7).texto).toBe("- [ ] a\n- [ ] b");
  });
  it("tarefa vira texto sem marcador", () => {
    expect(rodar(ciclarListaEChecklist, "- [ ] a\n- [x] b", 0, 15).texto).toBe("a\nb");
  });
  it("texto vira lista preservando o recuo", () => {
    expect(rodar(ciclarListaEChecklist, "  a\nb", 0, 5).texto).toBe("  - a\n- b");
  });
  it("mistura vira lista", () => {
    expect(rodar(ciclarListaEChecklist, "- a\n- [ ] b", 0, 11).texto).toBe("- a\n- b");
  });
  it("preserva recuo ao ir para tarefa e não mexe em linhas vazias", () => {
    expect(rodar(ciclarListaEChecklist, "  - a\n\n  - b", 0, 12).texto).toBe(
      "  - [ ] a\n\n  - [ ] b",
    );
  });
  it("só linhas vazias devolve true sem despachar", () => {
    const r = rodar(ciclarListaEChecklist, "\n", 0);
    expect(r.retorno).toBe(true);
    expect(r.despachou).toBe(false);
  });
});

describe("trocarLinhaParaBaixo e trocarLinhaParaCima", () => {
  it("troca a linha com a de baixo e a seleção acompanha", () => {
    const r = rodar(trocarLinhaParaBaixo, "aa\nbbb\nc", 1);
    expect(r.texto).toBe("bbb\naa\nc");
    expect(r.de).toBe(5);
  });
  it("move um bloco de várias linhas para baixo", () => {
    const r = rodar(trocarLinhaParaBaixo, "a\nb\nc\nd", 0, 3);
    expect(r.texto).toBe("c\na\nb\nd");
    expect(r.de).toBe(2);
    expect(r.ate).toBe(5);
  });
  it("move para cima", () => {
    const r = rodar(trocarLinhaParaCima, "a\nbb\nc", 3);
    expect(r.texto).toBe("bb\na\nc");
    expect(r.de).toBe(1);
  });
  it("no fim do documento devolve true sem mudar", () => {
    const r = rodar(trocarLinhaParaBaixo, "a\nb", 3);
    expect(r.retorno).toBe(true);
    expect(r.despachou).toBe(false);
  });
  it("no começo do documento devolve true sem mudar", () => {
    const r = rodar(trocarLinhaParaCima, "a\nb", 0);
    expect(r.retorno).toBe(true);
    expect(r.despachou).toBe(false);
  });
  it("mantém o mesmo número de quebras de linha", () => {
    const r = rodar(trocarLinhaParaBaixo, "a\nb\n", 0);
    expect(r.texto).toBe("b\na\n");
  });
});
