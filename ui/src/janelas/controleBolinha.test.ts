import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ATRASO_ABRIR_MS, ATRASO_FECHAR_MS, criarControleBolinha } from "./controleBolinha";

function montar() {
  const mudancas: boolean[] = [];
  const controle = criarControleBolinha({ aoMudar: (a) => mudancas.push(a) });
  return { controle, mudancas };
}

describe("temporização do card da bolinha", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("usa 280 ms para abrir e 400 ms para fechar", () => {
    expect(ATRASO_ABRIR_MS).toBe(280);
    expect(ATRASO_FECHAR_MS).toBe(400);
  });

  it("abre 280 ms depois de o mouse entrar", () => {
    const { controle, mudancas } = montar();
    controle.entrar();
    vi.advanceTimersByTime(279);
    expect(controle.estaAberto()).toBe(false);
    vi.advanceTimersByTime(1);
    expect(controle.estaAberto()).toBe(true);
    expect(mudancas).toEqual([true]);
  });

  it("não abre se o mouse sair antes dos 280 ms", () => {
    const { controle, mudancas } = montar();
    controle.entrar();
    vi.advanceTimersByTime(100);
    controle.sair();
    vi.advanceTimersByTime(1000);
    expect(controle.estaAberto()).toBe(false);
    expect(mudancas).toEqual([]);
  });

  it("fecha 400 ms depois de o mouse sair", () => {
    const { controle, mudancas } = montar();
    controle.abrirAgora();
    controle.sair();
    vi.advanceTimersByTime(399);
    expect(controle.estaAberto()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(controle.estaAberto()).toBe(false);
    expect(mudancas).toEqual([true, false]);
  });

  it("voltar antes dos 400 ms cancela o fechamento", () => {
    const { controle, mudancas } = montar();
    controle.abrirAgora();
    controle.sair();
    vi.advanceTimersByTime(300);
    controle.entrar();
    vi.advanceTimersByTime(1000);
    expect(controle.estaAberto()).toBe(true);
    expect(mudancas).toEqual([true]);
  });

  it("entradas repetidas não reiniciam o atraso de abrir", () => {
    const { controle } = montar();
    controle.entrar();
    vi.advanceTimersByTime(100);
    controle.entrar();
    vi.advanceTimersByTime(ATRASO_ABRIR_MS - 100);
    expect(controle.estaAberto()).toBe(true);
  });

  it("Tab ou clique abrem na hora", () => {
    const { controle, mudancas } = montar();
    controle.abrirAgora();
    expect(controle.estaAberto()).toBe(true);
    expect(mudancas).toEqual([true]);
    controle.abrirAgora();
    expect(mudancas).toEqual([true]);
  });

  it("Esc fecha na hora e cancela a espera de abrir", () => {
    const { controle, mudancas } = montar();
    controle.entrar();
    controle.fecharAgora();
    vi.advanceTimersByTime(1000);
    expect(controle.estaAberto()).toBe(false);
    expect(mudancas).toEqual([]);
    controle.abrirAgora();
    controle.fecharAgora();
    expect(mudancas).toEqual([true, false]);
  });

  it("o card fixado não recolhe ao tirar o mouse", () => {
    const { controle } = montar();
    controle.fixar(true);
    expect(controle.estaAberto()).toBe(true);
    expect(controle.estaFixado()).toBe(true);
    controle.sair();
    vi.advanceTimersByTime(5000);
    expect(controle.estaAberto()).toBe(true);
  });

  it("fixar durante a espera de fechar cancela o fechamento", () => {
    const { controle } = montar();
    controle.abrirAgora();
    controle.sair();
    vi.advanceTimersByTime(200);
    controle.fixar(true);
    vi.advanceTimersByTime(1000);
    expect(controle.estaAberto()).toBe(true);
  });

  it("Esc recolhe até o card fixado e solta a fixação", () => {
    const { controle } = montar();
    controle.fixar(true);
    controle.fecharAgora();
    expect(controle.estaAberto()).toBe(false);
    expect(controle.estaFixado()).toBe(false);
  });

  it("depois de soltar a fixação, sair volta a fechar", () => {
    const { controle } = montar();
    controle.fixar(true);
    controle.fixar(false);
    controle.sair();
    vi.advanceTimersByTime(400);
    expect(controle.estaAberto()).toBe(false);
  });

  it("destruir cancela os temporizadores", () => {
    const { controle, mudancas } = montar();
    controle.entrar();
    controle.destruir();
    vi.advanceTimersByTime(1000);
    expect(mudancas).toEqual([]);
  });
});
