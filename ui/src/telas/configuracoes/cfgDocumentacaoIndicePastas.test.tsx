/**
 * @vitest-environment happy-dom
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const mocks = vi.hoisted(() => ({
  gerarDocumentacao: vi.fn(),
  previaInserirMarcadoresDocumentacao: vi.fn(),
  inserirMarcadoresDocumentacao: vi.fn(),
  estadoModulosNativos: vi.fn(),
  reconstruirIndiceCofre: vi.fn(),
  lerPastasProjeto: vi.fn(),
  definirPastasProjeto: vi.fn(),
  aplicarPastasProjetoAgora: vi.fn(),
  inspecionarPastaProjeto: vi.fn(),
  escolherPasta: vi.fn(),
}));

vi.mock("../../api", () => ({
  gerarDocumentacao: mocks.gerarDocumentacao,
  previaInserirMarcadoresDocumentacao: mocks.previaInserirMarcadoresDocumentacao,
  inserirMarcadoresDocumentacao: mocks.inserirMarcadoresDocumentacao,
  estadoModulosNativos: mocks.estadoModulosNativos,
  reconstruirIndiceCofre: mocks.reconstruirIndiceCofre,
  lerPastasProjeto: mocks.lerPastasProjeto,
  definirPastasProjeto: mocks.definirPastasProjeto,
  aplicarPastasProjetoAgora: mocks.aplicarPastasProjetoAgora,
  inspecionarPastaProjeto: mocks.inspecionarPastaProjeto,
  escolherPasta: mocks.escolherPasta,
  mensagemDeErro: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

import { SecaoDocumentacao } from "./cfgDocumentacao";
import { SecaoIndice } from "./cfgIndice";
import { SecaoPastasProjeto } from "./cfgPastasProjeto";

let raiz: Root | null = null;
let container: HTMLDivElement | null = null;

function montar(elemento: React.ReactElement) {
  container = document.createElement("div");
  document.body.appendChild(container);
  raiz = createRoot(container);
  act(() => {
    raiz!.render(elemento);
  });
  return container;
}

function botaoPorTexto(el: HTMLElement, texto: string): HTMLButtonElement {
  const encontrado = Array.from(el.querySelectorAll("button")).find((b) => b.textContent?.includes(texto));
  if (!encontrado) throw new Error(`Botão "${texto}" não encontrado`);
  return encontrado;
}

beforeEach(() => {
  vi.clearAllMocks();
});

afterEach(() => {
  if (raiz) {
    act(() => {
      raiz!.unmount();
    });
    raiz = null;
  }
  container?.remove();
  container = null;
});

describe("SecaoDocumentacao (AIE-111)", () => {
  it("mostra resumo, destaca falhas e insere marcadores só após prévia e confirmação", async () => {
    mocks.gerarDocumentacao.mockResolvedValue([
      { caminho: "C:\\Cofre\\CLAUDE.md", situacao: "atualizado" },
      { caminho: "C:\\Cofre\\GEMINI.md", situacao: "sem marcadores: acrescente <!-- ai-ecosystem-2:catalogo:inicio -->" },
    ]);
    mocks.previaInserirMarcadoresDocumentacao.mockResolvedValue({
      caminho: "C:\\Cofre\\GEMINI.md",
      contexto_final: "# GEMINI\nRegras existentes",
      trecho_adicionado: "<!-- ai-ecosystem-2:catalogo:inicio -->\nbloco\n<!-- ai-ecosystem-2:catalogo:fim -->\n",
      fim_de_linha: "CRLF",
    });
    mocks.inserirMarcadoresDocumentacao.mockResolvedValue({
      caminho: "C:\\Cofre\\GEMINI.md",
      situacao: "atualizado",
    });

    const el = montar(<SecaoDocumentacao />);

    await act(async () => {
      botaoPorTexto(el, "Gerar catálogo").click();
    });

    expect(el.textContent).toContain("1 de 2 arquivos atualizados, 1 com problema.");
    expect(el.querySelector(".resultado-arquivo-problema")).not.toBeNull();
    expect(mocks.inserirMarcadoresDocumentacao).not.toHaveBeenCalled();

    await act(async () => {
      botaoPorTexto(el, "Inserir marcadores").click();
    });

    expect(mocks.previaInserirMarcadoresDocumentacao).toHaveBeenCalledWith("C:\\Cofre\\GEMINI.md");
    expect(mocks.inserirMarcadoresDocumentacao).not.toHaveBeenCalled();
    const dialogo = el.querySelector('[role="dialog"]');
    expect(dialogo).not.toBeNull();
    expect(dialogo?.textContent).toContain("CRLF");
    expect(dialogo?.textContent).toContain("Regras existentes");

    await act(async () => {
      botaoPorTexto(el, "Confirmar e inserir").click();
    });

    expect(mocks.inserirMarcadoresDocumentacao).toHaveBeenCalledWith("C:\\Cofre\\GEMINI.md");
    expect(el.querySelector('[role="dialog"]')).toBeNull();
    expect(el.textContent).toContain("2 de 2 arquivos atualizados.");
  });
});

describe("SecaoIndice (AIE-111)", () => {
  it("dispara reindexação real com tempo e exibe pastas excluídas do cofre", async () => {
    mocks.estadoModulosNativos.mockResolvedValue([
      {
        modulo: "ai-vault-search",
        nome: "AI Vault Search",
        aberto: true,
        erro: null,
        detalhe: {
          notas: 120,
          arquivos: 150,
          pronto: true,
          ultima_atualizacao: "2026-12-06T20:00:00Z",
          ultima_duracao_ms: 480,
          excluidas: ["Anexos", "Arquivo/Antigo"],
          erro: null,
        },
      },
    ]);
    mocks.reconstruirIndiceCofre.mockResolvedValue([
      {
        modulo: "ai-vault-search",
        nome: "AI Vault Search",
        aberto: true,
        erro: null,
        detalhe: {
          notas: 125,
          arquivos: 155,
          pronto: true,
          ultima_atualizacao: "2026-12-06T21:00:00Z",
          ultima_duracao_ms: 620,
          excluidas: ["Anexos", "Arquivo/Antigo"],
          erro: null,
        },
      },
    ]);

    const el = montar(<SecaoIndice />);
    await act(async () => {
      await Promise.resolve();
    });

    expect(el.textContent).toContain("Anexos");
    expect(el.textContent).toContain("Arquivo/Antigo");
    expect(el.textContent).toContain(".obsidian");

    await act(async () => {
      botaoPorTexto(el, "Atualizar índice").click();
    });

    expect(mocks.reconstruirIndiceCofre).toHaveBeenCalledTimes(1);
    expect(el.textContent).toContain("Índice atualizado: 125 notas e 155 arquivos em 620 ms.");
  });
});

describe("SecaoPastasProjeto (AIE-111)", () => {
  it("informa aplicação imediata quando destravado e aplica agora ao revalidar", async () => {
    mocks.lerPastasProjeto.mockResolvedValue({
      automatico: true,
      pastas: ["C:\\Projetos\\app"],
      pasta_mae: "C:\\Projetos",
      situacoes: [{ caminho: "C:\\Projetos\\app", existe: true, eh_diretorio: true, tem_git: true }],
      aplicado_agora: true,
    });
    mocks.inspecionarPastaProjeto.mockResolvedValue({
      caminho: "C:\\Projetos\\app",
      existe: true,
      eh_diretorio: true,
      tem_git: true,
    });
    mocks.aplicarPastasProjetoAgora.mockResolvedValue({
      automatico: true,
      pastas: ["C:\\Projetos\\app"],
      pasta_mae: "C:\\Projetos",
      situacoes: [{ caminho: "C:\\Projetos\\app", existe: true, eh_diretorio: true, tem_git: true }],
      aplicado_agora: true,
    });

    const el = montar(<SecaoPastasProjeto />);
    await act(async () => {
      await Promise.resolve();
    });

    expect(el.textContent).toContain("entram em vigor na hora");

    await act(async () => {
      botaoPorTexto(el, "Revalidar e aplicar agora").click();
    });

    expect(mocks.aplicarPastasProjetoAgora).toHaveBeenCalledTimes(1);
    expect(el.textContent).toContain("aplicadas agora às buscas");
  });
});
