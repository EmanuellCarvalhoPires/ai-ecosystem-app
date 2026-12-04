/**
 * @vitest-environment happy-dom
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";
import { definirSubvisaoGit } from "./estadoGit";
import { PainelEsquerdoGit } from "./PainelEsquerdoGit";

describe("PainelEsquerdoGit", () => {
  let raiz: Root | null = null;
  let el: HTMLDivElement | null = null;

  afterEach(() => {
    act(() => {
      raiz?.unmount();
      definirSubvisaoGit("controle");
    });
    el?.remove();
    raiz = null;
    el = null;
  });

  it("abre Configuração e Sync automático sem derrubar a renderização", () => {
    el = document.createElement("div");
    document.body.appendChild(el);
    raiz = createRoot(el);

    act(() => {
      raiz!.render(<PainelEsquerdoGit />);
    });

    act(() => {
      definirSubvisaoGit("config");
    });
    expect(el.textContent).toContain("Nenhum repositório cadastrado");

    act(() => {
      definirSubvisaoGit("sync");
    });
    expect(el.textContent).toContain("Adicionar repositório");

    act(() => {
      definirSubvisaoGit("controle");
    });
    expect(el.textContent).toContain("Sem repositório");
  });
});
