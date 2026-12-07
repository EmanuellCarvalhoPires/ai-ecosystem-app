/**
 * @vitest-environment happy-dom
 */
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import { act } from "react";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async () => null),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => undefined),
}));

import { BarraEdicao } from "./barraEdicao";

describe("BarraEdicao", () => {
  let raiz: Root | null = null;
  let conteiner: HTMLDivElement | null = null;
  let paiEditor: HTMLDivElement | null = null;
  let visao: EditorView | null = null;

  afterEach(() => {
    act(() => {
      raiz?.unmount();
    });
    visao?.destroy();
    conteiner?.remove();
    paiEditor?.remove();
    raiz = null;
    visao = null;
    conteiner = null;
    paiEditor = null;
    document.body.innerHTML = "";
  });

  function montarBarra({ somenteLeitura = false }: { somenteLeitura?: boolean } = {}) {
    paiEditor = document.createElement("div");
    document.body.appendChild(paiEditor);
    visao = new EditorView({
      parent: paiEditor,
      state: EditorState.create({ doc: "Texto de exemplo" }),
    });

    conteiner = document.createElement("div");
    document.body.appendChild(conteiner);
    raiz = createRoot(conteiner);

    const aoAlternarModo = vi.fn();
    act(() => {
      raiz!.render(
        <BarraEdicao
          visao={visao}
          modo="preview"
          somenteLeitura={somenteLeitura}
          aoAlternarModo={aoAlternarModo}
        />,
      );
    });
    return { aoAlternarModo };
  }

  function abrirMais() {
    const botaoMais = conteiner!.querySelector<HTMLButtonElement>("button.botao-edicao-mais");
    expect(botaoMais).not.toBeNull();
    act(() => {
      botaoMais!.click();
    });
    expect(document.body.querySelector(".barra-mais-popover")).not.toBeNull();
    return botaoMais!;
  }

  it("fecha o popover Mais ao clicar em outro botão da barra (ex.: Ver código-fonte e Negrito)", () => {
    const { aoAlternarModo } = montarBarra();

    abrirMais();
    const botaoModo = conteiner!.querySelector<HTMLButtonElement>("button.botao-edicao-modo");
    expect(botaoModo).not.toBeNull();
    act(() => {
      botaoModo!.click();
    });
    expect(aoAlternarModo).toHaveBeenCalledTimes(1);
    expect(document.body.querySelector(".barra-mais-popover")).toBeNull();

    abrirMais();
    const botaoNegrito = conteiner!.querySelector<HTMLButtonElement>(
      'button[aria-label="Negrito (Ctrl+B)"]',
    );
    expect(botaoNegrito).not.toBeNull();
    act(() => {
      botaoNegrito!.click();
    });
    expect(document.body.querySelector(".barra-mais-popover")).toBeNull();
  });

  it("fecha o popover Mais quando o foco sai para fora, mas mantém aberto ao focar a paleta de cores", () => {
    montarBarra();
    abrirMais();

    const botaoEscolherCor = document.body.querySelector<HTMLButtonElement>(
      'button[aria-label="Cor da fonte: escolher a cor"]',
    );
    expect(botaoEscolherCor).not.toBeNull();

    // Abrir a paleta move o foco para a amostra dentro de .paleta-cores: o popover deve continuar aberto.
    act(() => {
      botaoEscolherCor!.click();
    });
    expect(document.body.querySelector(".paleta-cores")).not.toBeNull();
    expect(document.body.querySelector(".barra-mais-popover")).not.toBeNull();

    // Quando o foco sai do popover para outro botão da barra, o popover fecha.
    const primeiroItem = document.body.querySelector<HTMLButtonElement>(
      ".barra-mais-popover button:not(:disabled)",
    );
    const botaoModo = conteiner!.querySelector<HTMLButtonElement>("button.botao-edicao-modo");
    expect(primeiroItem).not.toBeNull();
    expect(botaoModo).not.toBeNull();

    act(() => {
      primeiroItem!.focus();
      botaoModo!.focus();
    });
    expect(document.body.querySelector(".barra-mais-popover")).toBeNull();
  });
});
