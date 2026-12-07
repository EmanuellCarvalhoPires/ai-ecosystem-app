/**
 * @vitest-environment happy-dom
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BarraAbas } from "./BarraAbas";

describe("BarraAbas — botão do painel direito em janela estreita (A8)", () => {
  let raiz: Root | null = null;
  let el: HTMLDivElement | null = null;
  const globalAct = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };

  beforeEach(() => {
    globalAct.IS_REACT_ACT_ENVIRONMENT = true;
  });

  afterEach(() => {
    act(() => {
      raiz?.unmount();
    });
    el?.remove();
    raiz = null;
    el = null;
    delete globalAct.IS_REACT_ACT_ENVIRONMENT;
  });

  function renderizar(direitaDesabilitada: boolean, aoAlternarDireita = vi.fn()) {
    el = document.createElement("div");
    document.body.appendChild(el);
    raiz = createRoot(el);
    act(() => {
      raiz!.render(
        <BarraAbas
          abas={["sessoes"]}
          ativa="sessoes"
          situacoes={{}}
          esquerdaAberta
          direitaAberta={false}
          mostrarBotaoDireita
          direitaDesabilitada={direitaDesabilitada}
          aoAtivar={vi.fn()}
          aoFechar={vi.fn()}
          aoAlternarEsquerda={vi.fn()}
          aoAlternarDireita={aoAlternarDireita}
          aoMover={vi.fn()}
          aoFecharOutras={vi.fn()}
          aoFecharADireita={vi.fn()}
          aoCopiarCaminho={vi.fn()}
          aoCopiarCaminhoAbsoluto={vi.fn()}
          aoRevelar={vi.fn()}
        />,
      );
    });
    return el.querySelector<HTMLButtonElement>('button[aria-label="Mostrar ou ocultar o painel direito"]');
  }

  it("desabilita o botão do painel direito e explica o limite de 860px", () => {
    const aoAlternar = vi.fn();
    const botao = renderizar(true, aoAlternar);
    expect(botao).not.toBeNull();
    expect(botao?.disabled).toBe(true);
    expect(botao?.title).toContain("860px");
    act(() => {
      botao?.click();
    });
    expect(aoAlternar).not.toHaveBeenCalled();
  });

  it("habilita o botão normalmente acima de 860px", () => {
    const aoAlternar = vi.fn();
    const botao = renderizar(false, aoAlternar);
    expect(botao).not.toBeNull();
    expect(botao?.disabled).toBe(false);
    expect(botao?.title).toBe("Mostrar ou ocultar o painel direito");
    act(() => {
      botao?.click();
    });
    expect(aoAlternar).toHaveBeenCalledTimes(1);
  });
});
