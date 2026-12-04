import { describe, expect, it } from "vitest";
import { campoVisivel, decidirClique, ehCampoDitavel, posicionarChip, type ElementoCampo } from "./campoDitavel";

const campo = (extra: ElementoCampo): ElementoCampo => ({ ...extra });

describe("ehCampoDitavel", () => {
  it("aceita textarea e inputs de texto", () => {
    expect(ehCampoDitavel(campo({ tagName: "TEXTAREA" }))).toBe(true);
    expect(ehCampoDitavel(campo({ tagName: "INPUT", type: "text" }))).toBe(true);
    expect(ehCampoDitavel(campo({ tagName: "INPUT", type: "search" }))).toBe(true);
    expect(ehCampoDitavel(campo({ tagName: "input", type: "" }))).toBe(true);
  });

  it("aceita áreas editáveis (CodeMirror)", () => {
    expect(ehCampoDitavel(campo({ tagName: "DIV", isContentEditable: true }))).toBe(true);
    expect(ehCampoDitavel(campo({ tagName: "DIV", isContentEditable: false }))).toBe(false);
  });

  it("recusa senha, número, caixa de seleção e data", () => {
    for (const type of ["password", "number", "checkbox", "radio", "date", "file", "color", "range"]) {
      expect(ehCampoDitavel(campo({ tagName: "INPUT", type }))).toBe(false);
    }
  });

  it("recusa campo somente leitura, desabilitado ou ausente", () => {
    expect(ehCampoDitavel(campo({ tagName: "TEXTAREA", readOnly: true }))).toBe(false);
    expect(ehCampoDitavel(campo({ tagName: "INPUT", type: "text", disabled: true }))).toBe(false);
    expect(ehCampoDitavel(null)).toBe(false);
    expect(ehCampoDitavel(undefined)).toBe(false);
  });

  it("respeita data-sem-ditado e o próprio chip", () => {
    const dentro = campo({ tagName: "TEXTAREA", closest: () => ({}) });
    const fora = campo({ tagName: "TEXTAREA", closest: () => null });
    expect(ehCampoDitavel(dentro)).toBe(false);
    expect(ehCampoDitavel(fora)).toBe(true);
  });
});

describe("posicionarChip", () => {
  const janela = { largura: 1000, altura: 700 };
  const chip = { largura: 160, altura: 24 };

  it("fica acima do canto superior direito do campo", () => {
    const pos = posicionarChip({ left: 100, top: 200, right: 500, bottom: 300 }, chip, janela);
    expect(pos).toEqual({ left: 340, top: 172 });
  });

  it("vai para dentro do campo quando não há espaço em cima", () => {
    const pos = posicionarChip({ left: 100, top: 10, right: 500, bottom: 60 }, chip, janela);
    expect(pos.top).toBe(14);
  });

  it("não sai da janela pela direita nem pela esquerda", () => {
    expect(posicionarChip({ left: 900, top: 200, right: 1200, bottom: 260 }, chip, janela).left).toBe(836);
    expect(posicionarChip({ left: -300, top: 200, right: 20, bottom: 260 }, chip, janela).left).toBe(4);
  });

  it("não sai da janela por baixo", () => {
    const pos = posicionarChip({ left: 0, top: 900, right: 300, bottom: 950 }, chip, janela);
    expect(pos.top).toBeLessThanOrEqual(janela.altura - chip.altura - 4);
  });
});

describe("campoVisivel", () => {
  const janela = { largura: 800, altura: 600 };
  it("aceita campo à vista e recusa campo fora ou sem tamanho", () => {
    expect(campoVisivel({ left: 10, top: 10, right: 200, bottom: 50 }, janela)).toBe(true);
    expect(campoVisivel({ left: 10, top: 700, right: 200, bottom: 740 }, janela)).toBe(false);
    expect(campoVisivel({ left: 10, top: -80, right: 200, bottom: -10 }, janela)).toBe(false);
    expect(campoVisivel({ left: 10, top: 10, right: 10, bottom: 50 }, janela)).toBe(false);
  });
});

describe("decidirClique", () => {
  it("inicia quando nada grava", () => {
    expect(decidirClique(null, "handy")).toEqual({ tipo: "iniciar", modo: "handy" });
  });
  it("para quando clica no modo que já grava", () => {
    expect(decidirClique("sistema", "sistema")).toEqual({ tipo: "parar", modo: "sistema" });
  });
  it("troca quando clica no outro modo", () => {
    expect(decidirClique("handy", "sistema")).toEqual({ tipo: "trocar", de: "handy", para: "sistema" });
  });
});
