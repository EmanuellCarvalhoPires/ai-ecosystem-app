// AIE-91: Enter no fim de um item de lista continua a lista; em item vazio sai dela.
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorSelection, EditorState, type Transaction } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { extensaoMarkdown, mapaEnterLista } from "./markdown";

function enter(texto: string, cursor = texto.length): { texto: string; cursor: number; tratado: boolean } {
  const state = EditorState.create({
    doc: texto,
    selection: EditorSelection.cursor(cursor),
    extensions: [extensaoMarkdown()],
  });
  ensureSyntaxTree(state, state.doc.length, 5000);
  let final = state;
  const tratado = mapaEnterLista[0]!.run!({
    state,
    dispatch: (tr: Transaction) => {
      final = tr.state;
    },
  } as never);
  return { texto: final.doc.toString(), cursor: final.selection.main.head, tratado };
}

describe("Enter em listas do editor de notas", () => {
  it("lista numerada: cria o item seguinte numerado", () => {
    expect(enter("1. primeiro").texto).toBe("1. primeiro\n2. ");
    expect(enter("1. a\n2. b\n3. c").texto).toBe("1. a\n2. b\n3. c\n4. ");
  });

  it("lista numerada: Enter em item vazio sai da lista", () => {
    expect(enter("1. a\n2. b\n3. ").texto).toBe("1. a\n2. b\n");
    expect(enter("1. ").texto).toBe("");
  });

  it("lista com marcadores continua e sai no item vazio", () => {
    expect(enter("- a").texto).toBe("- a\n- ");
    expect(enter("- a\n- b\n- ").texto).toBe("- a\n- b\n");
  });

  it("lista de tarefas continua com a caixa vazia", () => {
    expect(enter("- [x] feito").texto).toBe("- [x] feito\n- [ ] ");
    expect(enter("- [ ] a").texto).toBe("- [ ] a\n- [ ] ");
  });

  it("fora de lista o comando não trata o Enter", () => {
    expect(enter("texto comum").tratado).toBe(false);
  });
});
