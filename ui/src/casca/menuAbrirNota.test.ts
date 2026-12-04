import { describe, expect, it, vi } from "vitest";
import {
  extensaoDoCaminho,
  itensMenuAbrirNota,
  temVisualizadorInterno,
} from "./menuAbrirNota";

describe("menuAbrirNota", () => {
  it("reconhece extensões com e sem visualizador interno", () => {
    expect(extensaoDoCaminho("Notas/Reunião.md")).toBe("md");
    expect(extensaoDoCaminho("Anexos\\Contrato.DOCX")).toBe("docx");
    expect(extensaoDoCaminho("LEIAME")).toBe("");
    expect(extensaoDoCaminho(".gitignore")).toBe("");

    for (const caminho of [
      "Nota.md",
      "Docs/Manual.docx",
      "Planilhas/Gastos.XLSX",
      "Docs/Guia.pdf",
      "Dados/tabela.csv",
      "Imagens/foto.png",
      "Imagens/foto.jpeg",
      "Imagens/icone.svg",
      "Quadros/Fluxo.canvas",
      "Bases/Lista.base",
      "Texto/config.json",
    ]) {
      expect(temVisualizadorInterno(caminho)).toBe(true);
    }

    for (const caminho of ["Anexos/slide.pptx", "Anexos/pacote.zip", "Anexos/video.mp4", "LEIAME"]) {
      expect(temVisualizadorInterno(caminho)).toBe(false);
    }
  });

  it("mantém o comportamento padrão de dois itens quando nenhum caminho é informado", () => {
    const aoAbrir = vi.fn();
    const aoAbrirNovaAba = vi.fn();
    const itens = itensMenuAbrirNota(aoAbrir, aoAbrirNovaAba);

    expect(itens.map((i) => i.id)).toEqual(["abrir", "abrir-nova-aba"]);
    itens[0].acao();
    itens[1].acao();
    expect(aoAbrir).toHaveBeenCalledTimes(1);
    expect(aoAbrirNovaAba).toHaveBeenCalledTimes(1);
  });

  it("mantém Abrir interno e adiciona Abrir no app padrão e Abrir no Explorer para extensões com visualizador", () => {
    const aoAbrir = vi.fn();
    const aoAbrirNovaAba = vi.fn();
    const aoAbrirNoAppPadrao = vi.fn();
    const aoAbrirNoExplorer = vi.fn();
    const itens = itensMenuAbrirNota(aoAbrir, aoAbrirNovaAba, {
      caminho: "Docs/Contrato.docx",
      aoAbrirNoAppPadrao,
      aoAbrirNoExplorer,
    });

    expect(itens.map((i) => [i.id, i.rotulo])).toEqual([
      ["abrir", "Abrir"],
      ["abrir-nova-aba", "Abrir em uma nova aba"],
      ["abrir-app-padrao", "Abrir no app padrão"],
      ["abrir-explorer", "Abrir no Explorer"],
    ]);

    itens[0].acao();
    expect(aoAbrir).toHaveBeenCalledTimes(1);
    expect(aoAbrirNoAppPadrao).not.toHaveBeenCalled();

    itens[1].acao();
    expect(aoAbrirNovaAba).toHaveBeenCalledTimes(1);

    itens[2].acao();
    expect(aoAbrirNoAppPadrao).toHaveBeenCalledWith("Docs/Contrato.docx");

    itens[3].acao();
    expect(aoAbrirNoExplorer).toHaveBeenCalledWith("Docs/Contrato.docx");
  });

  it("faz Abrir acionar o app padrão automaticamente quando a extensão não tem visualizador interno", () => {
    const aoAbrir = vi.fn();
    const aoAbrirNovaAba = vi.fn();
    const aoAbrirNoAppPadrao = vi.fn();
    const aoAbrirNoExplorer = vi.fn();
    const itens = itensMenuAbrirNota(aoAbrir, aoAbrirNovaAba, {
      caminho: "Anexos/Apresentacao.pptx",
      aoAbrirNoAppPadrao,
      aoAbrirNoExplorer,
    });

    expect(itens.map((i) => i.id)).toEqual([
      "abrir",
      "abrir-nova-aba",
      "abrir-app-padrao",
      "abrir-explorer",
    ]);

    itens[0].acao();
    expect(aoAbrir).not.toHaveBeenCalled();
    expect(aoAbrirNoAppPadrao).toHaveBeenCalledWith("Anexos/Apresentacao.pptx");

    itens[2].acao();
    expect(aoAbrirNoAppPadrao).toHaveBeenCalledTimes(2);

    itens[3].acao();
    expect(aoAbrirNoExplorer).toHaveBeenCalledWith("Anexos/Apresentacao.pptx");
  });

  it("encaminha falha assíncrona ao abrir no app padrão ou Explorer para aoErro", async () => {
    const aoErro = vi.fn();
    const itens = itensMenuAbrirNota(vi.fn(), vi.fn(), {
      caminho: "Anexos/Apresentacao.pptx",
      aoAbrirNoAppPadrao: () => Promise.reject(new Error("Sem aplicativo associado.")),
      aoAbrirNoExplorer: () => Promise.reject(new Error("Explorer indisponível.")),
      aoErro,
    });

    itens[0].acao();
    itens[3].acao();
    await Promise.resolve();
    await Promise.resolve();
    expect(aoErro).toHaveBeenCalledWith("Sem aplicativo associado.");
    expect(aoErro).toHaveBeenCalledWith("Explorer indisponível.");
  });
});
