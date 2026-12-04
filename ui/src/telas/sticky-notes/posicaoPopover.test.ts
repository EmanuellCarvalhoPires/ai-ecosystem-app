import { describe, expect, it } from "vitest";
import { posicionarPopover, type Retangulo } from "./posicaoPopover";

// Janela da nota flutuante: 300 x 320. O botão ⋯ fica na barra de 28 px, perto da direita.
const janela = { largura: 300, altura: 320 };
function botao(left: number, top = 2): Retangulo {
  return { left, right: left + 24, top, bottom: top + 24 };
}

describe("posição de menus e popovers", () => {
  it("abre para baixo e alinhado à direita do botão quando cabe", () => {
    const p = posicionarPopover(botao(220), { largura: 200, altura: 140 }, janela, "direita");
    expect(p.vertical).toBe("baixo");
    expect(p.deslocamentoX).toBe(0);
    expect(p.maxAltura).toBe(320 - 26 - 4 - 8);
  });

  it("traz para dentro da janela o popover alinhado à esquerda que passaria da borda direita", () => {
    // O botão de cor está a 150 px da esquerda; um popover de 206 px terminaria em 356.
    const p = posicionarPopover(botao(150), { largura: 206, altura: 80 }, janela, "esquerda");
    expect(p.deslocamentoX).toBe(300 - 8 - 206 - 150);
    expect(150 + p.deslocamentoX + 206).toBe(300 - 8);
  });

  it("traz para a direita o popover que passaria da borda esquerda", () => {
    const p = posicionarPopover(botao(10), { largura: 200, altura: 80 }, janela, "direita");
    // Alinhado à direita do botão (34) o popover começaria em -166.
    expect(34 - 200 + p.deslocamentoX).toBe(8);
  });

  it("abre para cima quando falta espaço embaixo e sobra em cima", () => {
    const area = { largura: 300, altura: 200 };
    const p = posicionarPopover(botao(220, 150), { largura: 200, altura: 120 }, area, "direita");
    expect(p.vertical).toBe("cima");
    expect(p.maxAltura).toBe(150 - 4 - 8);
  });

  it("sem espaço dos dois lados limita a altura ao lado maior e deixa rolar", () => {
    const area = { largura: 300, altura: 140 };
    const p = posicionarPopover(botao(220, 20), { largura: 200, altura: 400 }, area, "direita");
    expect(p.vertical).toBe("baixo");
    expect(p.maxAltura).toBe(140 - 44 - 4 - 8);
    expect(p.maxAltura).toBeLessThan(400);
  });

  it("popover mais largo que a janela fica com a margem dos dois lados", () => {
    const p = posicionarPopover(botao(220), { largura: 500, altura: 80 }, janela, "direita");
    expect(244 - 284 + p.deslocamentoX).toBe(8);
  });
});
