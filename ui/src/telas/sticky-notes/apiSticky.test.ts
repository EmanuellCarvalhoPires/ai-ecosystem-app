import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn(() => Promise.resolve(undefined));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => (invoke as (...a: unknown[]) => unknown)(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));

import { ANCORA_JANELA, focoAdicionar, focoEditar, janelaFlutuanteTamanho } from "./apiSticky";

describe("contrato com o Rust", () => {
  beforeEach(() => invoke.mockClear());

  it("o card cresce a partir do canto superior direito", async () => {
    await janelaFlutuanteTamanho("foco", 328, 300);
    expect(ANCORA_JANELA).toBe("cima-direita");
    expect(invoke).toHaveBeenCalledWith("janela_flutuante_tamanho", {
      rotulo: "foco",
      largura: 328,
      altura: 300,
      ancora: "cima-direita",
    });
  });

  it("adicionar envia o horário junto da duração pelo seam modulo_ui_comando", async () => {
    await focoAdicionar("Revisar", 30, "15:30");
    expect(invoke).toHaveBeenCalledWith("modulo_ui_comando", {
      id: "sticky-foco-ditado",
      comando: "foco_adicionar",
      argumentos: { titulo: "Revisar", duracao_min: 30, horario: "15:30" },
    });
  });

  it("editar envia o horário e nulo remove pelo seam modulo_ui_comando", async () => {
    await focoEditar(2, "Revisar", "Revisar o PR", null, null);
    expect(invoke).toHaveBeenCalledWith("modulo_ui_comando", {
      id: "sticky-foco-ditado",
      comando: "foco_editar",
      argumentos: {
        indice: 2,
        titulo_esperado: "Revisar",
        titulo: "Revisar o PR",
        duracao_min: null,
        horario: null,
      },
    });
  });
});
