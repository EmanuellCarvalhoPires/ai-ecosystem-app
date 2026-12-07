/**
 * @vitest-environment happy-dom
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AcaoProposta } from "./apiBusca";

async function lerCss(caminhoRelativo: string): Promise<string> {
  const moduloFs = "node:fs";
  const { readFileSync } = (await import(/* @vite-ignore */ moduloFs)) as {
    readFileSync: (caminho: URL, codificacao: "utf8") => string;
  };
  return readFileSync(new URL(caminhoRelativo, import.meta.url), "utf8");
}

vi.mock("./apiBusca", async () => {
  const real = await vi.importActual<typeof import("./apiBusca")>("./apiBusca");
  return {
    ...real,
    buscaAcaoAprovar: vi.fn().mockResolvedValue({ ok: true, mensagem: "Feito", saida: null }),
    buscaAcaoRecusar: vi.fn().mockResolvedValue(undefined),
  };
});

import { CartaoAcao } from "./CartaoAcao";

describe("CartaoAcao — lista completa e cópia sem rótulos (AIE-172)", () => {
  let raiz: Root | null = null;
  let el: HTMLDivElement | null = null;
  let writeText: ReturnType<typeof vi.fn>;
  const globalAct = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };

  beforeEach(() => {
    globalAct.IS_REACT_ACT_ENVIRONMENT = true;
    el = document.createElement("div");
    document.body.appendChild(el);
    raiz = createRoot(el);
    writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
  });

  afterEach(() => {
    act(() => {
      raiz?.unmount();
    });
    el?.remove();
    raiz = null;
    el = null;
    delete globalAct.IS_REACT_ACT_ENVIRONMENT;
  });

  it("criação: mostra todas as linhas de uma lista longa e Copiar envia só o conteúdo sem 'Adicionada:'", async () => {
    const linhas = Array.from({ length: 15 }, (_, i) => `- Cópia ${i + 1}: C:\\backends\\v2.${70 + i}.0\\llama-server.exe`);
    const conteudo = `# Relatório\n\n${linhas.join("\n")}`;
    const acao: AcaoProposta = {
      id: "a1",
      tipo: "criar_arquivo",
      titulo: "Criar relatório de cópias",
      caminho: "Relatorio.md",
      conteudo,
      conteudo_atual: null,
      comando: null,
      pasta: null,
      alerta: null,
    };

    act(() => {
      raiz?.render(<CartaoAcao acao={acao} />);
    });

    const textosRenderizados = Array.from(el!.querySelectorAll(".busca-diff-texto")).map((n) => n.textContent);
    expect(textosRenderizados).toHaveLength(17);
    expect(textosRenderizados[0]).toBe("# Relatório");
    expect(textosRenderizados[16]).toBe(linhas[14]);

    const botaoCopiar = el!.querySelector<HTMLButtonElement>('button[aria-label="Copiar o conteúdo proposto"]');
    expect(botaoCopiar).not.toBeNull();

    await act(async () => {
      botaoCopiar!.click();
    });

    expect(writeText).toHaveBeenCalledTimes(1);
    expect(writeText).toHaveBeenCalledWith(conteudo);
    expect(writeText.mock.calls[0]?.[0]).not.toContain("Adicionada:");
  });

  it("edição: Copiar envia só o conteúdo novo sem 'Adicionada:' nem 'Removida:' e permite ver arquivo inteiro", async () => {
    const atual = Array.from({ length: 12 }, (_, i) => `linha ${i + 1}`).join("\n");
    const novo = atual.replace("linha 6", "linha 6 atualizada");
    const acao: AcaoProposta = {
      id: "a2",
      tipo: "editar_arquivo",
      titulo: "Editar nota",
      caminho: "nota.md",
      conteudo: novo,
      conteudo_atual: atual,
      comando: null,
      pasta: null,
      alerta: null,
    };

    act(() => {
      raiz?.render(<CartaoAcao acao={acao} />);
    });

    const botaoCopiar = el!.querySelector<HTMLButtonElement>('button[aria-label="Copiar o conteúdo proposto"]');
    expect(botaoCopiar).not.toBeNull();
    await act(async () => {
      botaoCopiar!.click();
    });

    expect(writeText).toHaveBeenCalledWith(novo);
    expect(writeText.mock.calls[0]?.[0]).not.toContain("Adicionada:");
    expect(writeText.mock.calls[0]?.[0]).not.toContain("Removida:");

    const botaoVerTudo = Array.from(el!.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Mostrar o arquivo inteiro"),
    );
    expect(botaoVerTudo).toBeDefined();

    act(() => {
      botaoVerTudo!.click();
    });

    const textos = Array.from(el!.querySelectorAll(".busca-diff-texto")).map((n) => n.textContent);
    expect(textos).toContain("linha 1");
    expect(textos).toContain("linha 6 atualizada");
    expect(textos).toContain("linha 12");
  });

  it("comando e exclusão: exibe texto completo com classe is-quebra e copia comando/caminho exato", async () => {
    const comando = Array.from({ length: 10 }, (_, i) => `Copy-Item origem_${i}.txt destino_${i}.txt`).join("\n");
    const acaoCmd: AcaoProposta = {
      id: "a3",
      tipo: "executar_comando",
      titulo: "Copiar arquivos",
      caminho: null,
      conteudo: null,
      conteudo_atual: null,
      comando,
      pasta: "C:\\Projetos\\app",
      alerta: null,
    };

    act(() => {
      raiz?.render(<CartaoAcao acao={acaoCmd} />);
    });

    const dds = Array.from(el!.querySelectorAll("dd.is-quebra"));
    expect(dds.some((dd) => dd.textContent === comando)).toBe(true);

    const botaoCopiarCmd = el!.querySelector<HTMLButtonElement>('button[aria-label="Copiar o comando"]');
    expect(botaoCopiarCmd).not.toBeNull();
    await act(async () => {
      botaoCopiarCmd!.click();
    });
    expect(writeText).toHaveBeenCalledWith(comando);

    const acaoApagar: AcaoProposta = {
      id: "a4",
      tipo: "apagar",
      titulo: "Remover rascunho",
      caminho: "C:\\Cofre\\rascunho-antigo.md",
      conteudo: null,
      conteudo_atual: null,
      comando: null,
      pasta: null,
      alerta: null,
    };

    act(() => {
      raiz?.render(<CartaoAcao acao={acaoApagar} />);
    });

    const botaoCopiarCaminho = el!.querySelector<HTMLButtonElement>('button[aria-label="Copiar o caminho"]');
    expect(botaoCopiarCaminho).not.toBeNull();
    await act(async () => {
      botaoCopiarCaminho!.click();
    });
    expect(writeText).toHaveBeenCalledWith("C:\\Cofre\\rascunho-antigo.md");
  });

  it("CSS de busca protege rótulos do diff contra seleção e impede corte silencioso em dd.is-quebra", async () => {
    const css = await lerCss("../../estilos/busca.css");
    expect(css).toMatch(/\.busca-diff-linha\s+\.so-leitor\s*\{[^}]*user-select:\s*none;/s);
    expect(css).toMatch(/\.busca-diff-sinal\s*\{[^}]*user-select:\s*none;/s);
    expect(css).toMatch(/\.busca-diff-separador\s*\{[^}]*user-select:\s*none;/s);
    expect(css).toMatch(/\.busca-acao-dado\s+dd\.is-quebra\s*\{[^}]*overflow:\s*auto;[^}]*text-overflow:\s*clip;/s);
  });

  it("abrir_programa: marca como ação perigosa, exibe rótulo PT-BR e copia o caminho (AIE-214)", async () => {
    const acao: AcaoProposta = {
      id: "a5",
      tipo: "abrir_programa",
      titulo: "Abrir no Windows",
      caminho: "C:\\Scripts\\instalar.ps1",
      conteudo: null,
      conteudo_atual: null,
      comando: null,
      pasta: null,
      alerta: "Este arquivo executa código.",
    };

    act(() => {
      raiz?.render(<CartaoAcao acao={acao} />);
    });

    const article = el!.querySelector("article");
    expect(article?.className).toContain("busca-acao-perigosa");
    expect(article?.getAttribute("aria-label")).toContain("atenção");
    expect(el!.querySelector(".busca-acao-tipo")?.textContent).toBe("Abrir programa");
    expect(el!.querySelector("dt")?.textContent).toBe("Programa ou arquivo");
    expect(el!.querySelector(".busca-acao-garantia")?.textContent).toBe("Nada foi aberto antes da sua aprovação.");

    const botaoCopiar = el!.querySelector<HTMLButtonElement>('button[aria-label="Copiar o caminho"]');
    expect(botaoCopiar).not.toBeNull();
    await act(async () => {
      botaoCopiar!.click();
    });
    expect(writeText).toHaveBeenCalledWith("C:\\Scripts\\instalar.ps1");
  });
});
