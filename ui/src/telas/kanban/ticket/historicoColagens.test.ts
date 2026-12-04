import { describe, expect, it } from "vitest";
import { HistoricoColagens, acaoDeHistorico, type ColagemImagem } from "./historicoColagens";

function colagem(antes: string, depois: string, caminho = "anexos/a.png"): ColagemImagem {
  return {
    textoAntes: antes,
    textoDepois: depois,
    inicio: antes.length,
    fim: antes.length,
    itens: [{ arquivo: new File(["x"], "a.png", { type: "image/png" }), caminhoAnexo: caminho }],
  };
}

describe("HistoricoColagens", () => {
  it("desfaz a colagem só quando o texto ainda é o dela", () => {
    const h = new HistoricoColagens();
    const c = colagem("ola ", "ola ![a](anexos/a.png)");
    h.registrar(c);
    expect(h.proximaParaDesfazer("ola ![a](anexos/a.png)")).toBe(c);
    expect(h.proximaParaDesfazer("ola ![a](anexos/a.png) mais")).toBeNull();
  });

  it("desfazer move para refazer, que só vale com o texto de antes", () => {
    const h = new HistoricoColagens();
    const c = colagem("ola ", "ola ![a](anexos/a.png)");
    h.registrar(c);
    h.confirmarDesfeita();
    expect(h.tamanhoDesfazer).toBe(0);
    expect(h.proximaParaRefazer("ola ")).toBe(c);
    expect(h.proximaParaRefazer("outro")).toBeNull();
  });

  it("refazer devolve a colagem, com anexos novos, à pilha de desfazer", () => {
    const h = new HistoricoColagens();
    h.registrar(colagem("", "![a](anexos/a.png)"));
    h.confirmarDesfeita();
    const nova = colagem("", "![a](anexos/a-2.png)", "anexos/a-2.png");
    h.confirmarRefeita(nova);
    expect(h.tamanhoRefazer).toBe(0);
    expect(h.proximaParaDesfazer("![a](anexos/a-2.png)")).toBe(nova);
  });

  it("uma colagem nova descarta o que havia para refazer; limpar esvazia", () => {
    const h = new HistoricoColagens();
    h.registrar(colagem("", "![a](a.png)"));
    h.confirmarDesfeita();
    h.registrar(colagem("", "![b](b.png)"));
    expect(h.tamanhoRefazer).toBe(0);
    h.limpar();
    expect(h.tamanhoDesfazer).toBe(0);
  });
});

describe("acaoDeHistorico", () => {
  const base = { ctrlKey: true, metaKey: false, shiftKey: false, altKey: false };
  it("reconhece Ctrl+Z, Ctrl+Y e Ctrl+Shift+Z", () => {
    expect(acaoDeHistorico({ ...base, key: "z" })).toBe("desfazer");
    expect(acaoDeHistorico({ ...base, key: "Z", shiftKey: true })).toBe("refazer");
    expect(acaoDeHistorico({ ...base, key: "y" })).toBe("refazer");
  });
  it("ignora teclas sem Ctrl e com Alt", () => {
    expect(acaoDeHistorico({ ...base, ctrlKey: false, key: "z" })).toBeNull();
    expect(acaoDeHistorico({ ...base, altKey: true, key: "z" })).toBeNull();
    expect(acaoDeHistorico({ ...base, key: "a" })).toBeNull();
  });
});
