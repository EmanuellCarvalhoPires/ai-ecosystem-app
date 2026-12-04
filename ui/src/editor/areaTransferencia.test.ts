import { EditorSelection, EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import {
  copiarSelecao,
  colarNaSelecao,
  cortarSelecao,
  type AreaDeTransferencia,
} from "./areaTransferencia";

function visaoFalsa(doc: string, de: number, ate = de): EditorView {
  const visao = {
    state: EditorState.create({ doc, selection: EditorSelection.single(de, ate) }),
    dispatch(tr: Parameters<EditorState["update"]>[0] | { state: EditorState }) {
      visao.state = (tr as { state: EditorState }).state;
    },
    focus() {},
  };
  return visao as unknown as EditorView;
}

function areaFalsa(inicial = ""): AreaDeTransferencia & { texto: string } {
  const area = {
    texto: inicial,
    async lerTexto() {
      return area.texto;
    },
    async escreverTexto(t: string) {
      area.texto = t;
    },
  };
  return area;
}

const areaQuebrada: AreaDeTransferencia = {
  lerTexto: () => Promise.reject(new Error("negado")),
  escreverTexto: () => Promise.reject(new Error("negado")),
};

describe("copiarSelecao", () => {
  it("copia o texto selecionado", async () => {
    const area = areaFalsa();
    expect(await copiarSelecao(visaoFalsa("abc def", 0, 3), area)).toBe(true);
    expect(area.texto).toBe("abc");
  });
  it("sem seleção copia a linha inteira com o \\n", async () => {
    const area = areaFalsa();
    await copiarSelecao(visaoFalsa("um\ndois\ntrês", 5), area);
    expect(area.texto).toBe("dois\n");
  });
  it("devolve false sem lançar quando a área falha", async () => {
    expect(await copiarSelecao(visaoFalsa("a", 0, 1), areaQuebrada)).toBe(false);
  });
  it("documento vazio devolve false", async () => {
    expect(await copiarSelecao(visaoFalsa("", 0), areaFalsa())).toBe(false);
  });
});

describe("cortarSelecao", () => {
  it("corta o texto selecionado", async () => {
    const area = areaFalsa();
    const visao = visaoFalsa("abc def", 0, 4);
    expect(await cortarSelecao(visao, area)).toBe(true);
    expect(area.texto).toBe("abc ");
    expect(visao.state.doc.toString()).toBe("def");
  });
  it("sem seleção corta a linha inteira", async () => {
    const area = areaFalsa();
    const visao = visaoFalsa("um\ndois\ntrês", 5);
    await cortarSelecao(visao, area);
    expect(area.texto).toBe("dois\n");
    expect(visao.state.doc.toString()).toBe("um\ntrês");
  });
  it("cortar a última linha não deixa linha vazia sobrando", async () => {
    const visao = visaoFalsa("um\ndois", 5);
    await cortarSelecao(visao, areaFalsa());
    expect(visao.state.doc.toString()).toBe("um");
  });
  it("não apaga nada quando a área falha", async () => {
    const visao = visaoFalsa("abc", 0, 2);
    expect(await cortarSelecao(visao, areaQuebrada)).toBe(false);
    expect(visao.state.doc.toString()).toBe("abc");
  });
});

describe("colarNaSelecao", () => {
  it("substitui a seleção e põe o cursor no fim do texto colado", async () => {
    const visao = visaoFalsa("abc def", 0, 3);
    expect(await colarNaSelecao(visao, areaFalsa("XY"))).toBe(true);
    expect(visao.state.doc.toString()).toBe("XY def");
    expect(visao.state.selection.main.head).toBe(2);
  });
  it("converte \\r\\n em \\n", async () => {
    const visao = visaoFalsa("", 0);
    await colarNaSelecao(visao, areaFalsa("a\r\nb"));
    expect(visao.state.doc.toString()).toBe("a\nb");
  });
  it("texto vazio não faz nada", async () => {
    const visao = visaoFalsa("abc", 1);
    expect(await colarNaSelecao(visao, areaFalsa(""))).toBe(false);
    expect(visao.state.doc.toString()).toBe("abc");
  });
  it("devolve false sem lançar quando a leitura falha", async () => {
    expect(await colarNaSelecao(visaoFalsa("abc", 1), areaQuebrada)).toBe(false);
  });
});
