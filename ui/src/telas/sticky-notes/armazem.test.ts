import { describe, expect, it, vi } from "vitest";
import { criarArmazem, encerrarEscuta } from "./armazem";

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
});
