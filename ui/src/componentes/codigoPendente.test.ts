import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

import { confirmarCodigoPendente, descartarCodigoPendente, lerCodigoPendente } from "./codigoPendente";

describe("codigoPendente", () => {
  beforeEach(() => {
    descartarCodigoPendente();
    invoke.mockReset();
  });

  it("compartilha a mesma leitura em chamadas simultâneas (StrictMode) e só limpa após confirmação", async () => {
    const codigoSintetico = "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222";
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "codigo_recuperacao_pendente") return codigoSintetico;
      if (cmd === "confirmar_codigo_recuperacao") {
        return {
          configurado: true,
          destravado: true,
          segredos_destravados: true,
          codigo_pendente: false,
          porta: 28457,
          pasta_cofre: "C:\\Teste\\Cofre",
        };
      }
      return null;
    });

    const [a, b] = await Promise.all([lerCodigoPendente(), lerCodigoPendente()]);
    expect(a).toBe(codigoSintetico);
    expect(b).toBe(codigoSintetico);
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("codigo_recuperacao_pendente");

    const estado = await confirmarCodigoPendente();
    expect(estado.codigo_pendente).toBe(false);
    expect(invoke).toHaveBeenCalledWith("confirmar_codigo_recuperacao");

    // Após confirmação explícita, o cache local foi limpo e nova leitura consulta o backend.
    invoke.mockResolvedValueOnce(null);
    const depois = await lerCodigoPendente();
    expect(depois).toBeNull();
    expect(invoke).toHaveBeenLastCalledWith("codigo_recuperacao_pendente");
  });

  it("não trava o cache se o backend retornar null antes da criação", async () => {
    invoke.mockResolvedValueOnce(null).mockResolvedValueOnce("1234-5678-90AB-CDEF-1234-5678-90AB-CDEF");
    expect(await lerCodigoPendente()).toBeNull();
    expect(await lerCodigoPendente()).toBe("1234-5678-90AB-CDEF-1234-5678-90AB-CDEF");
    expect(invoke).toHaveBeenCalledTimes(2);
  });
});
