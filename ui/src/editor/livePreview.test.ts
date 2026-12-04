import { EditorState, type StateField } from "@codemirror/state";
import type { DecorationSet } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import { ControlePonteiroPreview } from "./livePreview";
import { extensaoSlotPropriedades } from "./slotPropriedades";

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
