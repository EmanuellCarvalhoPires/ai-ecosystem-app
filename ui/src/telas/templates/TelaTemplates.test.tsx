/**
 * @vitest-environment happy-dom
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import cssTemplates from "../../estilos/templates.css?raw";
import type { SchemaDeMolde } from "./formularioMolde";

const mocks = vi.hoisted(() => ({
  moldesListar: vi.fn(),
  moldeSchema: vi.fn(),
  moldePrevia: vi.fn(),
  moldeCriarNota: vi.fn(),
  confirmar: vi.fn(),
}));

vi.mock("./apiMoldes", () => ({
  moldesListar: mocks.moldesListar,
  moldeSchema: mocks.moldeSchema,
  moldePrevia: mocks.moldePrevia,
  moldeCriarNota: mocks.moldeCriarNota,
}));

vi.mock("../../componentes/DialogoConfirmacao", () => ({
  confirmar: mocks.confirmar,
}));

import { escolherMoldePainel } from "./estadoTemplates";
import { ListaTemplatesPainel } from "./ListaTemplatesPainel";
import { TelaTemplates } from "./TelaTemplates";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const SCHEMA_OVERWRITE: SchemaDeMolde = {
  id: "nota_sobrescrita",
  description: "Molde com colisão overwrite",
  targetPath: "Notas/{{ titulo }}.md",
  collisionRule: "overwrite",
  fields: [
    {
      name: "titulo",
      type: "string",
      required: true,
      description: "Título da nota",
    },
  ],
  notes: [],
  example: {},
};

async function esvaziarPromessas() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("TelaTemplates — porta de mão única e acessibilidade", () => {
  let raiz: Root | null = null;
  let conteiner: HTMLDivElement | null = null;

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.moldesListar.mockResolvedValue({
      templates: [
        { id: "nota_sobrescrita", description: "Molde overwrite" },
        { id: "nota_simples", description: "Molde simples" },
      ],
      problems: [],
    });
    mocks.moldeSchema.mockResolvedValue(SCHEMA_OVERWRITE);
    mocks.moldePrevia.mockResolvedValue({
      target_path: "Notas/Teste.md",
      markdown: "# Teste",
      warnings: [],
    });
    mocks.moldeCriarNota.mockResolvedValue({
      file_path: "Notas/Teste.md",
      renamed: false,
      warnings: [],
    });

    conteiner = document.createElement("div");
    document.body.appendChild(conteiner);
    raiz = createRoot(conteiner);
  });

  afterEach(async () => {
    if (raiz) {
      await act(async () => {
        raiz?.unmount();
      });
    }
    conteiner?.remove();
    raiz = null;
    conteiner = null;
  });

  it("em collisionRule overwrite, cancelar confirmar impede a chamada de moldeCriarNota (A6)", async () => {
    mocks.confirmar.mockResolvedValue(false);
    const aoAbrirNota = vi.fn();

    await act(async () => {
      raiz!.render(<TelaTemplates aoAbrirNota={aoAbrirNota} />);
    });
    await act(async () => {
      await escolherMoldePainel("nota_sobrescrita");
    });
    await esvaziarPromessas();

    const campoTitulo = conteiner!.querySelector<HTMLInputElement>("#molde-campo-titulo");
    expect(campoTitulo).not.toBeNull();

    await act(async () => {
      const definirValor = Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      )?.set;
      definirValor?.call(campoTitulo, "Minha Nota");
      campoTitulo!.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await esvaziarPromessas();

    const botaoCriar = conteiner!.querySelector<HTMLButtonElement>(".templates-botao-criar");
    expect(botaoCriar).not.toBeNull();
    expect(botaoCriar!.disabled).toBe(false);

    await act(async () => {
      botaoCriar!.click();
    });
    await esvaziarPromessas();

    expect(mocks.confirmar).toHaveBeenCalledTimes(1);
    expect(mocks.confirmar).toHaveBeenCalledWith(
      expect.objectContaining({
        titulo: "Sobrescrever nota se existir?",
        rotuloConfirmar: "Criar e sobrescrever",
        perigosa: true,
      }),
    );
    expect(mocks.moldeCriarNota).not.toHaveBeenCalled();
    expect(aoAbrirNota).not.toHaveBeenCalled();
  });

  it("em collisionRule overwrite, confirmar permite chamar moldeCriarNota (A6)", async () => {
    mocks.confirmar.mockResolvedValue(true);
    const aoAbrirNota = vi.fn();

    await act(async () => {
      raiz!.render(<TelaTemplates aoAbrirNota={aoAbrirNota} />);
    });
    await esvaziarPromessas();

    const campoTitulo = conteiner!.querySelector<HTMLInputElement>("#molde-campo-titulo");
    expect(campoTitulo).not.toBeNull();

    await act(async () => {
      const definirValor = Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      )?.set;
      definirValor?.call(campoTitulo, "Nota Confirmada");
      campoTitulo!.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await esvaziarPromessas();

    const botaoCriar = conteiner!.querySelector<HTMLButtonElement>(".templates-botao-criar");
    await act(async () => {
      botaoCriar!.click();
    });
    await esvaziarPromessas();

    expect(mocks.confirmar).toHaveBeenCalledTimes(1);
    expect(mocks.moldeCriarNota).toHaveBeenCalledTimes(1);
    expect(aoAbrirNota).toHaveBeenCalledWith("Notas/Teste.md");
  });

  it("ListaTemplatesPainel exibe OUTROS MOLDES quando há recentes (A13) e abre ModalNovoMolde via Modal (A5)", async () => {
    await act(async () => {
      raiz!.render(<ListaTemplatesPainel />);
    });
    await esvaziarPromessas();

    const rotulos = Array.from(
      conteiner!.querySelectorAll<HTMLElement>(".templates-grupo-rotulo"),
    ).map((el) => el.textContent?.trim());
    expect(rotulos).toContain("RECENTES");
    expect(rotulos).toContain("OUTROS MOLDES (1)");

    const botaoNovo = conteiner!.querySelector<HTMLButtonElement>(".templates-botao-novo-molde");
    expect(botaoNovo).not.toBeNull();
    await act(async () => {
      botaoNovo!.click();
    });

    const modal = conteiner!.querySelector<HTMLElement>('.fundo-modal .modal[role="dialog"]');
    expect(modal).not.toBeNull();
    expect(modal!.getAttribute("aria-labelledby")).toBe("templates-novo-molde-titulo");

    await act(async () => {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    });
    expect(conteiner!.querySelector('.fundo-modal .modal[role="dialog"]')).toBeNull();
  });
});

describe("templates.css — checks determinísticos de tokens e contraste (A9/A11)", () => {
  it("não contém margin: 2px, margin-top: 2px, padding: 1px nem box-shadow: var(--shadow-sm)", () => {
    expect(cssTemplates).not.toMatch(/margin:\s*2px/);
    expect(cssTemplates).not.toMatch(/margin-top:\s*2px/);
    expect(cssTemplates).not.toMatch(/padding:\s*1px/);
    expect(cssTemplates).not.toContain("box-shadow: var(--shadow-sm)");
  });

  it("não aplica color: var(--accent) sobre var(--sidebar) em .templates-destino-icone e .templates-previa-titulo", () => {
    const blocoDestino = /\.templates-destino-icone\s*\{[^}]*\}/.exec(cssTemplates)?.[0] ?? "";
    const blocoPreviaTitulo = /\.templates-previa-titulo\s*\{[^}]*\}/.exec(cssTemplates)?.[0] ?? "";
    expect(blocoDestino).not.toContain("color: var(--accent)");
    expect(blocoPreviaTitulo).not.toContain("color: var(--accent)");
  });
});
