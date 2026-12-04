import { describe, expect, it } from "vitest";
import { posicionarMenu } from "./posicionar";

const janela = { largura: 1000, altura: 800 };
const menu = { largura: 200, altura: 300 };

describe("posicionarMenu", () => {
  it("abre abaixo da âncora, alinhado à esquerda", () => {
    const ancora = { x: 100, y: 50, largura: 30, altura: 24 };
    expect(posicionarMenu(ancora, menu, janela)).toEqual({ x: 100, y: 74 });
  });

  it("alinha a borda direita do menu à da âncora quando não cabe na largura", () => {
    const ancora = { x: 900, y: 50, largura: 30, altura: 24 };
    expect(posicionarMenu(ancora, menu, janela)).toEqual({ x: 730, y: 74 });
  });

  it("abre acima quando não cabe embaixo e cabe em cima", () => {
    const ancora = { x: 100, y: 700, largura: 30, altura: 24 };
    expect(posicionarMenu(ancora, menu, janela)).toEqual({ x: 100, y: 400 });
  });

  it("fica embaixo (limitado à janela) quando não cabe nem em cima", () => {
    const ancora = { x: 100, y: 100, largura: 30, altura: 24 };
    const baixa = { largura: 200, altura: 140 };
    const pos = posicionarMenu(ancora, { largura: 200, altura: 300 }, baixa);
    expect(pos.y).toBe(8);
  });

  it("nunca sai da janela pela esquerda", () => {
    const ancora = { x: 2, y: 50, largura: 10, altura: 24 };
    const pos = posicionarMenu(ancora, { largura: 200, altura: 100 }, { largura: 120, altura: 800 });
    expect(pos.x).toBe(8);
  });

  it("menu maior que a janela fica na margem", () => {
    const ancora = { x: 50, y: 50, largura: 30, altura: 24 };
    const pos = posicionarMenu(ancora, { largura: 2000, altura: 2000 }, janela, 12);
    expect(pos).toEqual({ x: 12, y: 12 });
  });

  it("respeita a margem informada", () => {
    const ancora = { x: 995, y: 10, largura: 5, altura: 10 };
    const pos = posicionarMenu(ancora, { largura: 100, altura: 50 }, janela, 20);
    expect(pos.x).toBe(880);
    expect(pos.y).toBe(20);
  });
});
