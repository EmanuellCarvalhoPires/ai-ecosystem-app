import { describe, expect, it, vi } from "vitest";
import { criarGerenciadorHistorico, ErroHistorico, LIMITE_ACOES, type AcaoDesfazivel } from "./historicoAcoes";

function acao(rotulo: string, registro: string[] = []): AcaoDesfazivel {
  return {
    rotulo,
    desfazer: () => void registro.push(`desfez ${rotulo}`),
    refazer: () => void registro.push(`refez ${rotulo}`),
  };
}

describe("gerenciador de histórico de ações", () => {
  it("desfaz e refaz na ordem inversa do registro", async () => {
    const g = criarGerenciadorHistorico();
    const log: string[] = [];
    g.registrar("c", acao("a", log));
    g.registrar("c", acao("b", log));
    expect((await g.desfazer("c"))?.rotulo).toBe("b");
    expect((await g.desfazer("c"))?.rotulo).toBe("a");
    expect(await g.desfazer("c")).toBeNull();
    expect((await g.refazer("c"))?.sentido).toBe("refeito");
    expect(log).toEqual(["desfez b", "desfez a", "refez a"]);
  });

  it("uma ação nova apaga o que havia para refazer", async () => {
    const g = criarGerenciadorHistorico();
    g.registrar("c", acao("a"));
    await g.desfazer("c");
    expect(g.podeRefazer("c")).toBe(true);
    g.registrar("c", acao("b"));
    expect(g.podeRefazer("c")).toBe(false);
    expect(await g.refazer("c")).toBeNull();
  });

  it("guarda no máximo 100 ações por contexto", async () => {
    const g = criarGerenciadorHistorico();
    for (let i = 0; i < LIMITE_ACOES + 20; i++) g.registrar("c", acao(`a${i}`));
    let total = 0;
    while (await g.desfazer("c")) total++;
    expect(total).toBe(LIMITE_ACOES);
  });

  it("mantém pilhas separadas por contexto", async () => {
    const g = criarGerenciadorHistorico();
    g.registrar("x", acao("a"));
    expect(g.podeDesfazer("y")).toBe(false);
    expect(await g.desfazer("y")).toBeNull();
    expect(g.proximoRotulo("x")).toBe("a");
  });

  it("registrarNoAtivo só grava com contexto ativo", () => {
    const g = criarGerenciadorHistorico();
    g.registrarNoAtivo(acao("a"));
    g.ativarContexto("c");
    g.registrarNoAtivo(acao("b"));
    expect(g.proximoRotulo("c")).toBe("b");
    g.desativarContexto("outro");
    expect(g.contextoAtivo()).toBe("c");
    g.desativarContexto("c");
    expect(g.contextoAtivo()).toBeNull();
  });

  it("descarta a ação que falha e informa o erro", async () => {
    const g = criarGerenciadorHistorico();
    g.registrar("c", {
      rotulo: "ruim",
      desfazer: () => Promise.reject(new Error("sumiu")),
      refazer: () => undefined,
    });
    g.registrar("c", acao("boa"));
    await g.desfazer("c");
    await expect(g.desfazer("c")).rejects.toBeInstanceOf(ErroHistorico);
    expect(g.podeDesfazer("c")).toBe(false);
  });

  it("usa o delegado quando a pilha está vazia", async () => {
    const g = criarGerenciadorHistorico();
    const desfazer = vi.fn(() => true);
    g.definirDelegado("n", { rotulo: "edição da nota", desfazer, refazer: () => false });
    expect((await g.desfazer("n"))?.rotulo).toBe("edição da nota");
    expect(desfazer).toHaveBeenCalledTimes(1);
    expect(await g.refazer("n")).toBeNull();
    g.definirDelegado("n", null);
    expect(await g.desfazer("n")).toBeNull();
  });

  it("avisa os inscritos depois de desfazer e refazer", async () => {
    const g = criarGerenciadorHistorico();
    const ouvinte = vi.fn();
    const sair = g.inscrever(ouvinte);
    g.registrar("c", acao("a"));
    await g.desfazer("c");
    await g.refazer("c");
    expect(ouvinte).toHaveBeenCalledTimes(2);
    sair();
    await g.desfazer("c");
    expect(ouvinte).toHaveBeenCalledTimes(2);
  });

  it("serializa desfazeres simultâneos", async () => {
    const g = criarGerenciadorHistorico();
    const ordem: string[] = [];
    for (const nome of ["a", "b"]) {
      g.registrar("c", {
        rotulo: nome,
        desfazer: async () => {
          ordem.push(`ini ${nome}`);
          await Promise.resolve();
          ordem.push(`fim ${nome}`);
        },
        refazer: () => undefined,
      });
    }
    await Promise.all([g.desfazer("c"), g.desfazer("c")]);
    expect(ordem).toEqual(["ini b", "fim b", "ini a", "fim a"]);
  });
});
