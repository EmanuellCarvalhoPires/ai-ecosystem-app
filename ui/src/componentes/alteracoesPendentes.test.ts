import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  AVISO_DESCARTAR,
  haAlteracoesPendentes,
  inscreverAlteracoes,
  marcarAlteracoes,
  podeSairDaTela,
} from "./alteracoesPendentes";

describe("alterações pendentes", () => {
  beforeEach(() => {
    marcarAlteracoes("configuracoes", false);
    marcarAlteracoes("segredos", false);
  });

  it("marca e desmarca por tela", () => {
    expect(haAlteracoesPendentes("configuracoes")).toBe(false);
    marcarAlteracoes("configuracoes", true);
    expect(haAlteracoesPendentes("configuracoes")).toBe(true);
    expect(haAlteracoesPendentes("segredos")).toBe(false);
    marcarAlteracoes("configuracoes", false);
    expect(haAlteracoesPendentes("configuracoes")).toBe(false);
  });

  it("avisa os inscritos só quando o estado muda", () => {
    const aviso = vi.fn();
    const cancelar = inscreverAlteracoes(aviso);
    marcarAlteracoes("configuracoes", true);
    marcarAlteracoes("configuracoes", true);
    expect(aviso).toHaveBeenCalledTimes(1);
    marcarAlteracoes("configuracoes", false);
    expect(aviso).toHaveBeenCalledTimes(2);
    cancelar();
    marcarAlteracoes("configuracoes", true);
    expect(aviso).toHaveBeenCalledTimes(2);
  });

  it("sai sem perguntar quando não há alterações", async () => {
    const confirmador = vi.fn(async () => false);
    expect(await podeSairDaTela("configuracoes", confirmador)).toBe(true);
    expect(confirmador).not.toHaveBeenCalled();
  });

  it("com alterações, pergunta e respeita a resposta", async () => {
    marcarAlteracoes("configuracoes", true);
    const nao = vi.fn(async () => false);
    expect(await podeSairDaTela("configuracoes", nao)).toBe(false);
    expect(nao).toHaveBeenCalledWith(expect.objectContaining({ titulo: AVISO_DESCARTAR.titulo, perigosa: true }));
    const sim = vi.fn(async () => true);
    expect(await podeSairDaTela("configuracoes", sim)).toBe(true);
  });

  it("alterações de outra tela não bloqueiam", async () => {
    marcarAlteracoes("segredos", true);
    const confirmador = vi.fn(async () => false);
    expect(await podeSairDaTela("configuracoes", confirmador)).toBe(true);
  });
});
