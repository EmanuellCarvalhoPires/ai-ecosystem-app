import { afterEach, describe, expect, it, vi } from "vitest";
import { chamarComando, definirAdaptadorIpc, mensagemDeErro } from "./ipc";

afterEach(() => {
  definirAdaptadorIpc();
});

describe("mensagemDeErro", () => {
  it("normaliza string, Error e valores desconhecidos", () => {
    expect(mensagemDeErro("falha direta")).toBe("falha direta");
    expect(mensagemDeErro(new Error("erro padrão"))).toBe("erro padrão");
    expect(mensagemDeErro({ detalhe: 42 })).toBe("Algo deu errado. Tente de novo.");
    expect(mensagemDeErro(null)).toBe("Algo deu errado. Tente de novo.");
  });
});

describe("chamarComando", () => {
  it("encaminha comando e argumentos ao adaptador injetado", async () => {
    const chamadas: Array<{ comando: string; argumentos?: Record<string, unknown> }> = [];
    definirAdaptadorIpc(async <T>(comando: string, argumentos?: Record<string, unknown>) => {
      chamadas.push({ comando, argumentos });
      return { ok: true } as T;
    });

    const semArgs = await chamarComando<{ ok: boolean }>("estado_app");
    const comArgs = await chamarComando<{ ok: boolean }>("sticky_criar", { cor: 2 });

    expect(semArgs).toEqual({ ok: true });
    expect(comArgs).toEqual({ ok: true });
    expect(chamadas).toEqual([
      { comando: "estado_app", argumentos: undefined },
      { comando: "sticky_criar", argumentos: { cor: 2 } },
    ]);
  });

  it("normaliza rejeições em string ou valores desconhecidos para Error", async () => {
    definirAdaptadorIpc(async () => {
      throw "conflito: versão antiga";
    });
    await expect(chamarComando("sticky_salvar")).rejects.toThrow("conflito: versão antiga");

    definirAdaptadorIpc(async () => {
      throw 500;
    });
    await expect(chamarComando("estado_app")).rejects.toThrow("Algo deu errado. Tente de novo.");

    const original = new Error("erro já tipado");
    definirAdaptadorIpc(async () => {
      throw original;
    });
    await expect(chamarComando("estado_app")).rejects.toBe(original);
  });

  it("valida o formato da resposta no seam para barrar payloads malformados", async () => {
    const validarLista = (v: unknown): v is string[] =>
      Array.isArray(v) && v.every((item) => typeof item === "string");

    definirAdaptadorIpc(async <T>() => ({ erro: "módulo antigo" }) as T);

    await expect(
      chamarComando<string[]>("sticky_listar", undefined, {
        validar: validarLista,
        mensagemFormatoInvalido: "O módulo Sticky Notes retornou uma resposta inválida.",
      }),
    ).rejects.toThrow("O módulo Sticky Notes retornou uma resposta inválida.");

    await expect(
      chamarComando<string[]>("sticky_listar", undefined, { validar: validarLista }),
    ).rejects.toThrow("Resposta inválida do comando sticky_listar.");

    definirAdaptadorIpc(async <T>() => ["a", "b"] as T);
    await expect(
      chamarComando<string[]>("sticky_listar", undefined, { validar: validarLista }),
    ).resolves.toEqual(["a", "b"]);
  });

  it("permite restaurar o adaptador padrão sem passar argumentos", () => {
    const falso = vi.fn();
    definirAdaptadorIpc(falso);
    definirAdaptadorIpc();
    expect(falso).not.toHaveBeenCalled();
  });
});
