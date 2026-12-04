import { describe, expect, it } from "vitest";
import { iniciarArraste } from "./arrasteBolinha";

describe("iniciarArraste", () => {
  it("reduz a janela antes de começar o arraste nativo", async () => {
    const ordem: string[] = [];
    const ok = await iniciarArraste({
      reduzir: async () => {
        await Promise.resolve();
        ordem.push("reduzir");
      },
      arrastar: async () => {
        ordem.push("arrastar");
      },
      aindaApertado: () => true,
    });
    expect(ok).toBe(true);
    expect(ordem).toEqual(["reduzir", "arrastar"]);
  });

  it("não arrasta se o botão foi solto enquanto a janela encolhia", async () => {
    let apertado = true;
    let arrastou = false;
    const ok = await iniciarArraste({
      reduzir: async () => {
        apertado = false;
      },
      arrastar: async () => {
        arrastou = true;
      },
      aindaApertado: () => apertado,
    });
    expect(ok).toBe(false);
    expect(arrastou).toBe(false);
  });

  it("arrasta mesmo que reduzir falhe", async () => {
    let arrastou = false;
    const ok = await iniciarArraste({
      reduzir: () => Promise.reject(new Error("falhou")),
      arrastar: async () => {
        arrastou = true;
      },
      aindaApertado: () => true,
    });
    expect(ok).toBe(true);
    expect(arrastou).toBe(true);
  });

  it("devolve falso quando o arraste nativo falha", async () => {
    const ok = await iniciarArraste({
      reduzir: async () => undefined,
      arrastar: () => Promise.reject(new Error("sem janela")),
      aindaApertado: () => true,
    });
    expect(ok).toBe(false);
  });
});
