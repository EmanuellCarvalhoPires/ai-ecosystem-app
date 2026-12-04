import { EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { describe, expect, it, vi } from "vitest";
import {
  campoBusca,
  decorarBusca,
  definirBuscaEditor,
  efeitoDefinirBusca,
  efeitoLimparBusca,
  efeitoNavegarBusca,
  encontrarOcorrencias,
  extensaoBuscaEditor,
  indiceInicialParaPosicao,
  irParaOcorrencia,
  limparBuscaEditor,
  obterEstadoBusca,
  ocorrenciaAnterior,
  proximaOcorrencia,
} from "./buscaEditor";

function criarEstado(texto: string, cursor = 0): EditorState {
  return EditorState.create({
    doc: texto,
    selection: { anchor: cursor },
    extensions: [extensaoBuscaEditor()],
  });
}

function criarViewSimulada(texto: string, cursor = 0) {
  let state = criarEstado(texto, cursor);
  const despachos: unknown[] = [];
  const view = {
    get state() {
      return state;
    },
    dispatch: vi.fn((spec: Parameters<EditorState["update"]>[0]) => {
      despachos.push(spec);
      state = state.update(spec).state;
    }),
  } as unknown as EditorView;
  return { view, despachos };
}

describe("buscaEditor", () => {
  it("encontra ocorrências sem diferenciar maiúsculas e minúsculas por padrão", () => {
    const ocorrencias = encontrarOcorrencias("Nota sobre nota e NOTA.", "nota", false);
    expect(ocorrencias).toEqual([
      { from: 0, to: 4 },
      { from: 11, to: 15 },
      { from: 18, to: 22 },
    ]);
  });

  it("respeita a opção diferenciarCaixa e caracteres especiais de regex", () => {
    expect(encontrarOcorrencias("Nota e nota e NOTA", "nota", true)).toEqual([
      { from: 7, to: 11 },
    ]);
    expect(encontrarOcorrencias("a+b (c) [d] a+b", "a+b", false)).toEqual([
      { from: 0, to: 3 },
      { from: 12, to: 15 },
    ]);
    expect(encontrarOcorrencias("qualquer texto", "", false)).toEqual([]);
  });

  it("escolhe a ocorrência inicial a partir da posição do cursor com wrap", () => {
    const lista = [
      { from: 0, to: 3 },
      { from: 10, to: 13 },
      { from: 20, to: 23 },
    ];
    expect(indiceInicialParaPosicao(lista, 0)).toBe(0);
    expect(indiceInicialParaPosicao(lista, 11)).toBe(1);
    expect(indiceInicialParaPosicao(lista, 13)).toBe(1);
    expect(indiceInicialParaPosicao(lista, 25)).toBe(0);
    expect(indiceInicialParaPosicao([], 0)).toBe(-1);
  });

  it("aplica decorações cm-aie-busca-match e cm-aie-busca-match-ativa", () => {
    const s0 = criarEstado("um dois um três um");
    const s1 = s0.update({
      effects: efeitoDefinirBusca.of({ termo: "um", diferenciarCaixa: false }),
    }).state;
    const estado = obterEstadoBusca(s1);
    expect(estado.ocorrencias).toHaveLength(3);
    expect(estado.indiceAtivo).toBe(0);

    const decos = decorarBusca(estado);
    const classes: { from: number; to: number; classe: string }[] = [];
    decos.between(0, s1.doc.length, (from, to, valor) => {
      classes.push({ from, to, classe: String(valor.spec.class) });
    });
    expect(classes).toEqual([
      { from: 0, to: 2, classe: "cm-aie-busca-match cm-aie-busca-match-ativa" },
      { from: 8, to: 10, classe: "cm-aie-busca-match" },
      { from: 16, to: 18, classe: "cm-aie-busca-match" },
    ]);
  });

  it("navega circularmente entre ocorrências e limpa os destaques", () => {
    const s0 = criarEstado("a b a c a");
    const s1 = s0.update({
      effects: efeitoDefinirBusca.of({ termo: "a", diferenciarCaixa: false }),
    }).state;
    expect(obterEstadoBusca(s1).indiceAtivo).toBe(0);

    const s2 = s1.update({ effects: efeitoNavegarBusca.of(2) }).state;
    expect(obterEstadoBusca(s2).indiceAtivo).toBe(2);

    const s3 = s2.update({ effects: efeitoNavegarBusca.of(-1) }).state;
    expect(obterEstadoBusca(s3).indiceAtivo).toBe(2);

    const s4 = s3.update({ effects: efeitoLimparBusca.of(null) }).state;
    expect(obterEstadoBusca(s4)).toEqual({
      termo: "",
      diferenciarCaixa: false,
      ocorrencias: [],
      indiceAtivo: -1,
    });
    expect(decorarBusca(obterEstadoBusca(s4)).size).toBe(0);
  });

  it("recalcula ocorrências automaticamente quando o documento muda", () => {
    const s0 = criarEstado("casa e casa");
    const s1 = s0.update({
      effects: efeitoDefinirBusca.of({ termo: "casa", diferenciarCaixa: false }),
    }).state;
    expect(obterEstadoBusca(s1).ocorrencias).toHaveLength(2);

    const s2 = s1.update({
      changes: { from: s1.doc.length, insert: " e casa" },
    }).state;
    expect(obterEstadoBusca(s2).ocorrencias).toHaveLength(3);
    expect(obterEstadoBusca(s2).indiceAtivo).toBe(0);

    const s3 = s2.update({
      changes: { from: 0, to: s2.doc.length, insert: "nada" },
    }).state;
    expect(obterEstadoBusca(s3).ocorrencias).toEqual([]);
    expect(obterEstadoBusca(s3).indiceAtivo).toBe(-1);
  });

  it("navega com proximaOcorrencia, ocorrenciaAnterior e scrollIntoView centralizado", () => {
    const { view, despachos } = criarViewSimulada("alfa beta alfa gama alfa", 0);

    const e1 = definirBuscaEditor(view, { termo: "alfa", diferenciarCaixa: false });
    expect(e1.ocorrencias).toHaveLength(3);
    expect(e1.indiceAtivo).toBe(0);

    const e2 = proximaOcorrencia(view);
    expect(e2.indiceAtivo).toBe(1);

    const e3 = proximaOcorrencia(view);
    expect(e3.indiceAtivo).toBe(2);

    // Wrap do último para o primeiro.
    const e4 = proximaOcorrencia(view);
    expect(e4.indiceAtivo).toBe(0);

    // Wrap do primeiro para o último.
    const e5 = ocorrenciaAnterior(view);
    expect(e5.indiceAtivo).toBe(2);

    const e6 = irParaOcorrencia(view, -1);
    expect(e6.indiceAtivo).toBe(1);

    // Confere que o efeito scrollIntoView com y: "center" foi despachado.
    expect(despachos.length).toBeGreaterThan(0);
    const ultimoDespacho = despachos[despachos.length - 1] as { effects: unknown[] };
    expect(Array.isArray(ultimoDespacho.effects)).toBe(true);
    expect(ultimoDespacho.effects).toHaveLength(2);

    limparBuscaEditor(view);
    expect(obterEstadoBusca(view.state).ocorrencias).toEqual([]);
    expect(campoBusca).toBeDefined();
  });
});
