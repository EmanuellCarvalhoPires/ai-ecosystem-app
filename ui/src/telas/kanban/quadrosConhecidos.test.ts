import { afterEach, describe, expect, it, vi } from "vitest";
import { caminhoEhQuadro, criarQuadrosConhecidos, normalizarCaminho } from "./quadrosConhecidos";

afterEach(() => {
  vi.useRealTimers();
});

describe("normalizarCaminho", () => {
  it("troca barras invertidas, tira ./ e / iniciais e ignora maiúsculas", () => {
    expect(normalizarCaminho("Projetos\\Quadro.MD")).toBe("projetos/quadro.md");
    expect(normalizarCaminho("./Projetos//Quadro.md")).toBe("projetos/quadro.md");
    expect(normalizarCaminho("/Quadro.md")).toBe("quadro.md");
  });
});

describe("caminhoEhQuadro", () => {
  const quadros = ["Projetos/Quadro.md", "Tickets/Board.md"];

  it("reconhece o quadro apesar de barras e maiúsculas", () => {
    expect(caminhoEhQuadro("projetos\\quadro.md", quadros)).toBe(true);
    expect(caminhoEhQuadro("TICKETS/BOARD.MD", quadros)).toBe(true);
  });

  it("não confunde notas parecidas", () => {
    expect(caminhoEhQuadro("Projetos/Quadro 2.md", quadros)).toBe(false);
    expect(caminhoEhQuadro("Quadro.md", quadros)).toBe(false);
    expect(caminhoEhQuadro("Qualquer.md", [])).toBe(false);
  });
});

describe("criarQuadrosConhecidos", () => {
  it("usa o cache dentro da validade e busca de novo depois dela", async () => {
    let relogio = 1_000;
    const buscar = vi.fn(async () => ["A.md"]);
    const q = criarQuadrosConhecidos({ buscar, agora: () => relogio, validadeMs: 30_000 });
    expect(q.consultarEmCache("A.md")).toBeNull();
    expect(await q.ehQuadro("A.md")).toBe(true);
    expect(q.consultarEmCache("a.md")).toBe(true);
    expect(q.consultarEmCache("B.md")).toBe(false);
    expect(await q.ehQuadro("B.md")).toBe(false);
    expect(buscar).toHaveBeenCalledTimes(1);
    relogio += 30_001;
    expect(q.consultarEmCache("A.md")).toBeNull();
    expect(await q.ehQuadro("A.md")).toBe(true);
    expect(buscar).toHaveBeenCalledTimes(2);
  });

  it("junta chamadas simultâneas numa só busca", async () => {
    let liberar: (v: string[]) => void = () => undefined;
    const buscar = vi.fn(() => new Promise<string[]>((r) => (liberar = r)));
    const q = criarQuadrosConhecidos({ buscar });
    const a = q.ehQuadro("A.md");
    const b = q.ehQuadro("B.md");
    liberar(["A.md"]);
    expect(await a).toBe(true);
    expect(await b).toBe(false);
    expect(buscar).toHaveBeenCalledTimes(1);
  });

  it("devolve false em erro e não insiste dentro da validade da falha", async () => {
    const buscar = vi.fn(async () => {
      throw new Error("módulo fechado");
    });
    const q = criarQuadrosConhecidos({ buscar });
    expect(await q.ehQuadro("A.md")).toBe(false);
    expect(await q.ehQuadro("A.md")).toBe(false);
    expect(buscar).toHaveBeenCalledTimes(1);
  });

  it("devolve false se a busca passar do limite de espera", async () => {
    vi.useFakeTimers();
    const buscar = vi.fn(() => new Promise<string[]>(() => undefined));
    const q = criarQuadrosConhecidos({ buscar, limiteEsperaMs: 1_500 });
    const resultado = q.ehQuadro("A.md");
    await vi.advanceTimersByTimeAsync(1_500);
    expect(await resultado).toBe(false);
  });

  it("invalidar descarta o cache", async () => {
    const buscar = vi.fn(async () => ["A.md"]);
    const q = criarQuadrosConhecidos({ buscar });
    await q.ehQuadro("A.md");
    q.invalidar();
    expect(q.consultarEmCache("A.md")).toBeNull();
  });
});
