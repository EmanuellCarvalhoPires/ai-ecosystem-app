/**
 * @vitest-environment happy-dom
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { FileText } from "lucide-react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../navegacao/apiNavegacao", () => ({
  cofreArvore: vi.fn().mockResolvedValue([]),
}));

import { AcoesArquivo, CabecalhoArquivo } from "./PartesVisualizador";

describe("PartesVisualizador — ações do arquivo (AIE-115)", () => {
  let raiz: Root | null = null;
  let el: HTMLDivElement | null = null;
  const globalAct = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };

  beforeEach(() => {
    globalAct.IS_REACT_ACT_ENVIRONMENT = true;
    el = document.createElement("div");
    document.body.appendChild(el);
    raiz = createRoot(el);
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

  it("executa abrir no app padrão, mostrar na pasta e copiar caminho", async () => {
    const aoAbrir = vi.fn();
    const aoPasta = vi.fn();
    const aoCopiar = vi.fn().mockResolvedValue(undefined);

    act(() => {
      raiz!.render(
        <AcoesArquivo
          caminho="Docs/Relatorio.docx"
          aoAbrirNoAppPadrao={aoAbrir}
          aoMostrarNaPasta={aoPasta}
          aoCopiarCaminho={aoCopiar}
        />,
      );
    });

    const btnAbrir = el!.querySelector<HTMLButtonElement>('button[aria-label="Abrir no app padrão"]');
    const btnPasta = el!.querySelector<HTMLButtonElement>('button[aria-label="Mostrar na pasta"]');
    const btnCopiar = el!.querySelector<HTMLButtonElement>('button[aria-label="Copiar caminho"]');

    expect(btnAbrir).not.toBeNull();
    expect(btnPasta).not.toBeNull();
    expect(btnCopiar).not.toBeNull();

    await act(async () => {
      btnAbrir!.click();
      btnPasta!.click();
      btnCopiar!.click();
    });

    expect(aoAbrir).toHaveBeenCalledWith("Docs/Relatorio.docx");
    expect(aoPasta).toHaveBeenCalledWith("Docs/Relatorio.docx");
    expect(aoCopiar).toHaveBeenCalledWith("Docs/Relatorio.docx");

    const btnCopiado = el!.querySelector<HTMLButtonElement>('button[data-copiado="true"]');
    expect(btnCopiado).not.toBeNull();
    expect(btnCopiado?.getAttribute("aria-label")).toBe("Caminho copiado");
    expect(el!.querySelector('[role="status"]')?.textContent).toBe("Caminho copiado.");
  });

  it("exibe rótulos visíveis quando mostrarRotulos está ativo", () => {
    act(() => {
      raiz!.render(<AcoesArquivo caminho="Anexos/Arquivo.bin" mostrarRotulos />);
    });

    const textos = Array.from(el!.querySelectorAll("button")).map((b) => b.textContent);
    expect(textos).toEqual(["Abrir no app padrão", "Mostrar na pasta", "Copiar caminho"]);
  });

  it("inclui as três ações no CabecalhoArquivo", async () => {
    await act(async () => {
      raiz!.render(
        <CabecalhoArquivo
          caminho="Planilhas/Vendas.xlsx"
          icone={<FileText aria-hidden />}
          somenteLeitura
        />,
      );
    });

    expect(el!.querySelector("h2")?.textContent).toBe("Vendas.xlsx");
    expect(el!.querySelector('button[aria-label="Abrir no app padrão"]')).not.toBeNull();
    expect(el!.querySelector('button[aria-label="Mostrar na pasta"]')).not.toBeNull();
    expect(el!.querySelector('button[aria-label="Copiar caminho"]')).not.toBeNull();
  });
});
