import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

import { listarChamadas } from "./api";

describe("listarChamadas", () => {
  beforeEach(() => {
    invoke.mockReset();
    invoke.mockResolvedValue([]);
  });

  it("não manda `texto` e `busca` juntos (no Rust são o mesmo campo)", async () => {
    await listarChamadas({ texto: "erro", so_erros: false, limite: 0 });
    const [comando, args] = invoke.mock.calls[0];
    expect(comando).toBe("listar_chamadas");
    expect(args.filtro).not.toHaveProperty("texto");
    expect(args.filtro.busca).toBe("erro");
  });

  it("aceita o filtro só com `busca`", async () => {
    await listarChamadas({ busca: "tool", so_erros: true, limite: 10 });
    const args = invoke.mock.calls[0][1];
    expect(args.filtro).toMatchObject({ busca: "tool", so_erros: true, limite: 10 });
    expect(args.filtro).not.toHaveProperty("texto");
  });
});
