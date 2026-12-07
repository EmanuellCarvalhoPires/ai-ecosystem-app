import { afterEach, describe, expect, it, vi } from "vitest";
import {
  criarArmazem,
  definirAdaptadorEventosTauri,
  encerrarEscuta,
  escutarEventoTauri,
  type OuvinteEventoTauri,
} from "./armazem";

afterEach(() => {
  definirAdaptadorEventosTauri();
});

describe("armazém compartilhado", () => {
  it("liga ao primeiro assinante e desliga ao sair o último", () => {
    const desfazer = vi.fn();
    const iniciar = vi.fn(() => desfazer);
    const armazem = criarArmazem(0, iniciar);

    const sair1 = armazem.assinar(() => undefined);
    const sair2 = armazem.assinar(() => undefined);
    expect(iniciar).toHaveBeenCalledTimes(1);

    sair1();
    expect(desfazer).not.toHaveBeenCalled();
    sair2();
    expect(desfazer).toHaveBeenCalledTimes(1);

    armazem.assinar(() => undefined);
    expect(iniciar).toHaveBeenCalledTimes(2);
  });

  it("avisa os assinantes só quando o estado muda", () => {
    const armazem = criarArmazem({ n: 1 }, () => () => undefined);
    const aviso = vi.fn();
    armazem.assinar(aviso);

    armazem.definir((a) => a);
    expect(aviso).not.toHaveBeenCalled();

    armazem.definir((a) => ({ n: a.n + 1 }));
    expect(aviso).toHaveBeenCalledTimes(1);
    expect(armazem.ler()).toEqual({ n: 2 });
  });

  it("o iniciar pode alterar o estado", () => {
    const armazem = criarArmazem(0, (definir) => {
      definir(() => 7);
      return () => undefined;
    });
    armazem.assinar(() => undefined);
    expect(armazem.ler()).toBe(7);
  });

  it("funciona sem callback iniciar opcional", () => {
    const armazem = criarArmazem("inicial");
    const aviso = vi.fn();
    const sair = armazem.assinar(aviso);
    armazem.definir(() => "novo");
    expect(aviso).toHaveBeenCalledTimes(1);
    expect(armazem.ler()).toBe("novo");
    sair();
  });
});

describe("encerrar escuta", () => {
  it("chama a função de desfazer ao encerrar", async () => {
    const desfazer = vi.fn();
    const encerrar = encerrarEscuta(Promise.resolve(desfazer));
    await Promise.resolve();
    encerrar();
    expect(desfazer).toHaveBeenCalledTimes(1);
  });

  it("encerrar antes de a escuta resolver desfaz assim que ela resolve", async () => {
    const desfazer = vi.fn();
    let resolver: (fn: () => void) => void = () => undefined;
    const encerrar = encerrarEscuta(new Promise<() => void>((r) => (resolver = r)));
    encerrar();
    resolver(desfazer);
    await Promise.resolve();
    await Promise.resolve();
    expect(desfazer).toHaveBeenCalledTimes(1);
  });

  it("ignora falha ao registrar a escuta sem rejeição não tratada", async () => {
    const encerrar = encerrarEscuta(Promise.reject(new Error("sem runtime")));
    await Promise.resolve();
    expect(() => encerrar()).not.toThrow();
  });
});

describe("escutarEventoTauri com adaptador injetável", () => {
  it("entrega payloads do evento e limpa ao cancelar a assinatura", async () => {
    const ouvintes = new Map<string, Set<OuvinteEventoTauri<unknown>>>();
    const desfazerSpy = vi.fn();

    definirAdaptadorEventosTauri(async (evento, aoReceber) => {
      const conjunto = ouvintes.get(evento) ?? new Set();
      conjunto.add(aoReceber as OuvinteEventoTauri<unknown>);
      ouvintes.set(evento, conjunto);
      return () => {
        desfazerSpy(evento);
        conjunto.delete(aoReceber as OuvinteEventoTauri<unknown>);
      };
    });

    const recebidos: Array<{ id: string }> = [];
    const parar = escutarEventoTauri<{ id: string }>("sticky-mudou", (p) => recebidos.push(p));

    await Promise.resolve();
    for (const fn of ouvintes.get("sticky-mudou") ?? []) fn({ id: "1" });
    expect(recebidos).toEqual([{ id: "1" }]);

    parar();
    expect(desfazerSpy).toHaveBeenCalledWith("sticky-mudou");
    for (const fn of ouvintes.get("sticky-mudou") ?? []) fn({ id: "2" });
    expect(recebidos).toEqual([{ id: "1" }]);
  });

  it("cancela escuta que resolve tarde e ignora entregas após o cancelamento", async () => {
    const desfazer = vi.fn();
    let entregar: (payload: string) => void = () => undefined;
    let resolverListen: (fn: () => void) => void = () => undefined;

    definirAdaptadorEventosTauri((_evento, aoReceber) => {
      entregar = aoReceber as (payload: string) => void;
      return new Promise<() => void>((r) => {
        resolverListen = r;
      });
    });

    const recebidos: string[] = [];
    const parar = escutarEventoTauri<string>("evento-tardio", (p) => recebidos.push(p));

    // Desmonta antes de o listen() resolver e recebe entrega antes do unlisten rodar.
    parar();
    entregar("atrasado");
    expect(recebidos).toEqual([]);

    resolverListen(desfazer);
    await Promise.resolve();
    await Promise.resolve();
    expect(desfazer).toHaveBeenCalledTimes(1);
  });

  it("não lança se o adaptador falhar sincronamente", () => {
    definirAdaptadorEventosTauri(() => {
      throw new Error("fora do Tauri");
    });

    const parar = escutarEventoTauri("qualquer", () => undefined);
    expect(() => parar()).not.toThrow();
  });
});
