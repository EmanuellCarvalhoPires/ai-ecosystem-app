import { history, undo } from "@codemirror/commands";
import { acceptChunk, getChunks, rejectChunk } from "@codemirror/merge";
import { EditorState, type StateField, type TransactionSpec } from "@codemirror/state";
import type { DecorationSet, EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import {
  ControlePonteiroPreview,
  campoTabelas,
  extensaoDoModo,
} from "./livePreview";
import { extensaoMarkdown } from "./markdown";
import {
  compartimentoProposta,
  diffResolvido,
  emDiff,
  encerrarProposta,
  iniciarProposta,
} from "./proposta";
import { tabelaDeveFicarBruta } from "./regrasPreview";
import { extensaoSlotPropriedades } from "./slotPropriedades";
import { TabelaWidget } from "./tabelaWidget";

describe("ControlePonteiroPreview", () => {
  it("adia o recálculo de decorações durante todo o clique/arraste até o mouseup", () => {
    const controle = new ControlePonteiroPreview();

    // Ignora outros botões que não o principal.
    controle.aoPressionar(2);
    expect(controle.estaPressionado()).toBe(false);
    expect(
      controle.deveAdiar({
        selectionSet: true,
        docChanged: false,
        viewportChanged: false,
        mudouModo: false,
        mudouArvore: false,
        forcou: false,
      }),
    ).toBe(false);

    // Botão principal: mantém adiado durante atualizações de seleção (ex.: arraste no mousemove).
    controle.aoPressionar(0);
    expect(controle.estaPressionado()).toBe(true);
    expect(
      controle.deveAdiar({
        selectionSet: true,
        docChanged: false,
        viewportChanged: false,
        mudouModo: false,
        mudouArvore: false,
        forcou: false,
      }),
    ).toBe(true);
    expect(
      controle.deveAdiar({
        selectionSet: true,
        docChanged: false,
        viewportChanged: false,
        mudouModo: false,
        mudouArvore: false,
        forcou: false,
      }),
    ).toBe(true);

    // Só libera ao soltar o botão e sinaliza que houve recálculo adiado.
    expect(controle.aoSoltar()).toBe(true);
    expect(controle.estaPressionado()).toBe(false);
    expect(controle.aoSoltar()).toBe(false);
  });

  it("não solicita recálculo ao soltar quando nenhuma seleção mudou durante o clique", () => {
    const controle = new ControlePonteiroPreview();
    controle.aoPressionar(0);
    expect(controle.aoSoltar()).toBe(false);
    expect(controle.estaPressionado()).toBe(false);
  });

  it("não adia quando o documento, a viewport, o modo ou a árvore mudaram", () => {
    const controle = new ControlePonteiroPreview();
    controle.aoPressionar(0);

    expect(
      controle.deveAdiar({
        selectionSet: true,
        docChanged: true,
        viewportChanged: false,
        mudouModo: false,
        mudouArvore: false,
        forcou: false,
      }),
    ).toBe(false);
    expect(controle.aoSoltar()).toBe(false);

    controle.aoPressionar(0);
    expect(
      controle.deveAdiar({
        selectionSet: true,
        docChanged: false,
        viewportChanged: false,
        mudouModo: false,
        mudouArvore: false,
        forcou: true,
      }),
    ).toBe(false);
    expect(controle.aoSoltar()).toBe(false);
  });
});

describe("extensaoSlotPropriedades", () => {
  it("preserva a última altura conhecida do slot quando destacado da tela", () => {
    let alturaSimulada = 124;
    const slotFalso = {
      get offsetHeight() {
        return alturaSimulada;
      },
    } as unknown as HTMLElement;

    const extensao = extensaoSlotPropriedades(slotFalso) as StateField<DecorationSet>;
    const estado = EditorState.create({ doc: "teste", extensions: [extensao] });
    const conjunto = estado.field(extensao);
    const cursor = conjunto.iter();
    const widget = cursor.value?.spec?.widget as { estimatedHeight: number } | undefined;
    expect(widget).toBeDefined();
    expect(widget?.estimatedHeight).toBe(124);
    alturaSimulada = 0;
    expect(widget?.estimatedHeight).toBe(124);
  });
});

describe("tabelaDeveFicarBruta (lógica pura)", () => {
  const tabela = { from: 10, to: 50 };

  it("sem proposta e sem seleção mantém a tabela como widget", () => {
    expect(tabelaDeveFicarBruta(tabela, [])).toBe(false);
    expect(tabelaDeveFicarBruta(tabela, [], [])).toBe(false);
  });

  it("fica bruta quando uma proposta toca o interior ou as bordas da tabela", () => {
    expect(tabelaDeveFicarBruta(tabela, [{ from: 20, to: 30 }])).toBe(true);
    expect(tabelaDeveFicarBruta(tabela, [{ from: 10, to: 10 }])).toBe(true);
    expect(tabelaDeveFicarBruta(tabela, [{ from: 50, to: 50 }])).toBe(true);
    expect(tabelaDeveFicarBruta(tabela, [{ from: 0, to: 15 }])).toBe(true);
    expect(tabelaDeveFicarBruta(tabela, [{ from: 45, to: 70 }])).toBe(true);
  });

  it("continua como widget quando propostas estão fora da tabela", () => {
    expect(tabelaDeveFicarBruta(tabela, [{ from: 0, to: 9 }])).toBe(false);
    expect(tabelaDeveFicarBruta(tabela, [{ from: 51, to: 80 }])).toBe(false);
  });

  it("fica bruta quando a seleção toca a tabela e continua widget quando fora", () => {
    expect(tabelaDeveFicarBruta(tabela, [], [{ from: 25, to: 25 }])).toBe(true);
    expect(tabelaDeveFicarBruta(tabela, [], [{ from: 5, to: 12 }])).toBe(true);
    expect(tabelaDeveFicarBruta(tabela, [], [{ from: 0, to: 9 }])).toBe(false);
    expect(tabelaDeveFicarBruta(tabela, [], [{ from: 51, to: 55 }])).toBe(false);
  });
});

describe("campoTabelas com proposta de edição (AIE-114)", () => {
  function criarEditorFalso(doc: string) {
    let state = EditorState.create({
      doc,
      extensions: [
        history(),
        extensaoMarkdown(),
        extensaoDoModo("preview"),
        campoTabelas,
        compartimentoProposta.of([]),
      ],
    });
    const view = {
      get state() {
        return state;
      },
      dispatch(...specs: TransactionSpec[]) {
        state = state.update(...specs).state;
      },
    } as unknown as EditorView;
    return {
      view,
      get state() {
        return state;
      },
    };
  }

  function widgetsDeTabela(state: EditorState): Array<{ de: number; ate: number; texto: string }> {
    const lista: Array<{ de: number; ate: number; texto: string }> = [];
    state.field(campoTabelas).between(0, state.doc.length, (de, ate, dec) => {
      const widget = dec.spec.widget;
      if (widget instanceof TabelaWidget) {
        lista.push({ de, ate, texto: widget.textoBruto });
      }
    });
    return lista;
  }

  const tabelaBase = [
    "| Item | Status |",
    "| --- | --- |",
    "| A | Pendente |",
    "| B | Feito |",
  ].join("\n");

  it("mostra a tabela bruta quando proposta altera célula, cabeçalho ou linha e volta a widget ao decidir", () => {
    const editor = criarEditorFalso(tabelaBase);
    expect(widgetsDeTabela(editor.state)).toHaveLength(1);

    // 1) Proposta altera uma célula
    const propostoCelula = tabelaBase.replace("Pendente", "Concluído");
    expect(iniciarProposta(editor.view, propostoCelula)).not.toBeNull();
    expect(widgetsDeTabela(editor.state)).toHaveLength(0);

    // Aceita o único trecho (acceptChunk não altera doc, só os chunks do merge)
    const chunks = getChunks(editor.state)!.chunks;
    expect(chunks).toHaveLength(1);
    expect(acceptChunk(editor.view, chunks[0].fromB)).toBe(true);
    expect(diffResolvido(editor.state)).toBe(true);

    // A tabela volta imediatamente a ser widget com o conteúdo final
    const depoisAceitar = widgetsDeTabela(editor.state);
    expect(depoisAceitar).toHaveLength(1);
    expect(depoisAceitar[0].texto).toContain("Concluído");

    // Encerra o diff e testa Ctrl+Z (undo) desfazendo a aceitação
    encerrarProposta(editor.view);
    expect(undo(editor.view)).toBe(true);
    expect(editor.state.doc.toString()).toBe(tabelaBase);
    const depoisUndo = widgetsDeTabela(editor.state);
    expect(depoisUndo).toHaveLength(1);
    expect(depoisUndo[0].texto).toContain("Pendente");
  });

  it("recusar trecho na tabela devolve o conteúdo original como widget", () => {
    const editor = criarEditorFalso(tabelaBase);
    const propostoCabecalho = tabelaBase.replace("| Item | Status |", "| Tarefa | Situação |");
    expect(iniciarProposta(editor.view, propostoCabecalho)).not.toBeNull();
    expect(widgetsDeTabela(editor.state)).toHaveLength(0);

    const chunks = getChunks(editor.state)!.chunks;
    expect(rejectChunk(editor.view, chunks[0].fromB)).toBe(true);
    expect(editor.state.doc.toString()).toBe(tabelaBase);
    const widgets = widgetsDeTabela(editor.state);
    expect(widgets).toHaveLength(1);
    expect(widgets[0].texto).toContain("| Item | Status |");
  });

  it("só desmonta a tabela tocada e mantém o diff aberto enquanto houver outro trecho pendente", () => {
    const tabela2 = ["| X | Y |", "| --- | --- |", "| 1 | 2 |"].join("\n");
    const docBase = `Introdução\n\n${tabelaBase}\n\n${tabela2}`;
    const docProposto = `Introdução editada\n\n${tabelaBase}\n| C | Novo |\n\n${tabela2}`;

    const editor = criarEditorFalso(docBase);
    expect(widgetsDeTabela(editor.state)).toHaveLength(2);

    expect(iniciarProposta(editor.view, docProposto)).not.toBeNull();
    // Apenas a segunda tabela (não tocada) permanece como widget
    const widgetsDurante = widgetsDeTabela(editor.state);
    expect(widgetsDurante).toHaveLength(1);
    expect(widgetsDurante[0].texto).toBe(tabela2);

    // Aceita apenas o trecho da primeira tabela: ela volta a widget, mas o diff segue ativo
    const chunks = getChunks(editor.state)!.chunks;
    expect(chunks).toHaveLength(2);
    expect(acceptChunk(editor.view, chunks[1].fromB)).toBe(true);
    expect(emDiff(editor.state)).toBe(true);
    expect(diffResolvido(editor.state)).toBe(false);
    expect(widgetsDeTabela(editor.state)).toHaveLength(2);
  });
});
