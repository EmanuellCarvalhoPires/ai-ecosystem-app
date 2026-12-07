/**
 * @vitest-environment happy-dom
 */
import { act, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigKanbanTela, Quadro } from "../apiKanban";
import { ProvedorKanban, type ValorContextoKanban } from "../ContextoKanban";
import { moverCardNoQuadro } from "../kanban";
import { statusVisualDaColuna } from "./ColunaKanban";
import { VisaoBoard } from "./VisaoBoard";

const { mockMoverCardComHistorico, mockMoverColunaComHistorico, mockListarArquivados } = vi.hoisted(
  () => ({
    mockMoverCardComHistorico: vi.fn(),
    mockMoverColunaComHistorico: vi.fn(),
    mockListarArquivados: vi.fn(),
  }),
);

vi.mock("../acoesKanban", async (importOriginal) => {
  const original = await importOriginal<typeof import("../acoesKanban")>();
  return {
    ...original,
    moverCardComHistorico: mockMoverCardComHistorico,
    moverColunaComHistorico: mockMoverColunaComHistorico,
  };
});

vi.mock("../apiKanban", async (importOriginal) => {
  const original = await importOriginal<typeof import("../apiKanban")>();
  return {
    ...original,
    kanbanListarArquivados: mockListarArquivados,
  };
});

function criarQuadroBase(): Quadro {
  return {
    filePath: "Projetos/Quadro.md",
    title: "Quadro de Teste",
    columns: [
      {
        id: "col-a-fazer",
        name: "A Fazer",
        cards: [
          {
            id: "card-1",
            rawText: "- [ ] [[Tickets/T1|Tarefa 1]]",
            title: "Tarefa 1",
            key: "KB-1",
            isTicket: true,
            notePath: "Tickets/T1.md",
            ticketData: {
              fileTitle: "T1",
              filePath: "Tickets/T1.md",
              key: "KB-1",
              title: "Tarefa 1",
              status: "A Fazer",
              labels: [],
              members: [],
              customFields: {},
              description: "",
              checklists: [],
              comments: [],
              activity: [],
              attachments: [],
              links: [],
              notes: [],
              kanbans: [],
              logs: [],
              skills: [],
            },
          },
        ],
      },
      { id: "col-andamento", name: "Em Andamento", cards: [] },
      { id: "col-concluido", name: "Concluído", done: true, cards: [] },
    ],
    archived: [],
    frontmatter: {},
    rawContent: "",
  };
}

const CONFIG_PADRAO: ConfigKanbanTela = {
  aviso: null,
  usuarioAtivo: "Teste",
  coresEtiquetas: {},
  camposPersonalizados: [],
  favoritas: { claude: [], antigravity: [] },
  exibirBadgeDescricao: true,
};

function reordenarColunas(q: Quadro, de: number, para: number): Quadro {
  const colunas = [...q.columns];
  const [movida] = colunas.splice(de, 1);
  colunas.splice(para, 0, movida);
  return { ...q, columns: colunas };
}

function HarnessBoard({ quadroInicial }: { quadroInicial: Quadro }) {
  const [quadro, setQuadro] = useState<Quadro>(quadroInicial);
  const valor: ValorContextoKanban = {
    quadro,
    config: CONFIG_PADRAO,
    editavel: true,
    caminho: quadro.filePath,
    aplicarQuadro: (novo) => setQuadro(novo),
    recarregar: async () => {},
    abrirTicket: vi.fn(),
    fecharTicket: vi.fn(),
    ticketAberto: null,
    abrirCampo: vi.fn(),
    abrirImportarJira: vi.fn(),
    aoAbrirNota: vi.fn(),
    aoAbrirNotaNoEditor: vi.fn(),
    animacoesKanbanAtivas: false,
  };
  return (
    <ProvedorKanban valor={valor}>
      <VisaoBoard />
    </ProvedorKanban>
  );
}

describe("VisaoBoard — teclado A5 e reordenação de colunas A10", () => {
  let raiz: Root | null = null;
  let el: HTMLDivElement | null = null;
  const globalAct = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };

  beforeEach(() => {
    globalAct.IS_REACT_ACT_ENVIRONMENT = true;
    mockListarArquivados.mockResolvedValue([]);
    mockMoverCardComHistorico.mockReset();
    mockMoverColunaComHistorico.mockReset();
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

  async function montar(quadroInicial: Quadro) {
    el = document.createElement("div");
    document.body.appendChild(el);
    raiz = createRoot(el);
    await act(async () => {
      raiz!.render(<HarnessBoard quadroInicial={quadroInicial} />);
    });
    return el;
  }

  it("A5: Alt+ArrowRight consecutivo mantém foco no card e impede vazamento nas extremidades", async () => {
    let estadoServidor = criarQuadroBase();
    mockMoverCardComHistorico.mockImplementation(
      async (_caminho: string, idCard: string, _de: unknown, para: { coluna: string; indice: number }) => {
        estadoServidor = moverCardNoQuadro(estadoServidor, idCard, para.coluna, para.indice) ?? estadoServidor;
        return estadoServidor;
      },
    );

    const container = await montar(estadoServidor);
    const cardInicial = container.querySelector<HTMLElement>('[data-card-id="card-1"]');
    expect(cardInicial).not.toBeNull();
    cardInicial!.focus();
    expect(document.activeElement).toBe(cardInicial);

    // Extremidade esquerda: Alt+ArrowLeft não move, mas chama preventDefault() e preserva foco
    const evEsquerda = new KeyboardEvent("keydown", {
      key: "ArrowLeft",
      altKey: true,
      bubbles: true,
      cancelable: true,
    });
    await act(async () => {
      document.activeElement!.dispatchEvent(evEsquerda);
    });
    expect(evEsquerda.defaultPrevented).toBe(true);
    expect(mockMoverCardComHistorico).not.toHaveBeenCalled();
    expect((document.activeElement as HTMLElement | null)?.dataset.cardId).toBe("card-1");

    // 1º Alt+ArrowRight: "A Fazer" -> "Em Andamento"
    const evDir1 = new KeyboardEvent("keydown", {
      key: "ArrowRight",
      altKey: true,
      bubbles: true,
      cancelable: true,
    });
    await act(async () => {
      document.activeElement!.dispatchEvent(evDir1);
    });
    expect(evDir1.defaultPrevented).toBe(true);
    expect(mockMoverCardComHistorico).toHaveBeenCalledTimes(1);
    const ativo1 = document.activeElement as HTMLElement | null;
    expect(ativo1?.dataset.cardId).toBe("card-1");
    expect(ativo1?.dataset.columnName).toBe("Em Andamento");

    const status = container.querySelector<HTMLElement>('.ai-kanban-sr-only[role="status"]');
    expect(status?.textContent).toContain("Em Andamento");

    // 2º Alt+ArrowRight consecutivo: "Em Andamento" -> "Concluído"
    const evDir2 = new KeyboardEvent("keydown", {
      key: "ArrowRight",
      altKey: true,
      bubbles: true,
      cancelable: true,
    });
    await act(async () => {
      document.activeElement!.dispatchEvent(evDir2);
    });
    expect(evDir2.defaultPrevented).toBe(true);
    expect(mockMoverCardComHistorico).toHaveBeenCalledTimes(2);
    const ativo2 = document.activeElement as HTMLElement | null;
    expect(ativo2?.dataset.cardId).toBe("card-1");
    expect(ativo2?.dataset.columnName).toBe("Concluído");
    expect(status?.textContent).toContain("Concluído");

    // 3º Alt+ArrowRight na extremidade direita: preventDefault() ativo, sem nova chamada e foco mantido
    const evDir3 = new KeyboardEvent("keydown", {
      key: "ArrowRight",
      altKey: true,
      bubbles: true,
      cancelable: true,
    });
    await act(async () => {
      document.activeElement!.dispatchEvent(evDir3);
    });
    expect(evDir3.defaultPrevented).toBe(true);
    expect(mockMoverCardComHistorico).toHaveBeenCalledTimes(2);
    expect((document.activeElement as HTMLElement | null)?.dataset.cardId).toBe("card-1");
    expect((document.activeElement as HTMLElement | null)?.dataset.columnName).toBe("Concluído");
  });

  it("A10: reordena colunas pelo menu sem drag-and-drop e desabilita nas extremidades", async () => {
    let estadoServidor = criarQuadroBase();
    mockMoverColunaComHistorico.mockImplementation(
      async (_caminho: string, _nome: string, de: number, para: number) => {
        estadoServidor = reordenarColunas(estadoServidor, de, para);
        return estadoServidor;
      },
    );

    const container = await montar(estadoServidor);
    const botoesMenu = () =>
      Array.from(container.querySelectorAll<HTMLButtonElement>('button[aria-label="Ações da lista"]'));

    // Abre menu da primeira coluna ("A Fazer"): esquerda desabilitada, direita habilitada
    await act(async () => {
      botoesMenu()[0].click();
    });
    const itemEsqPrimeiro = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')).find(
      (b) => b.textContent?.includes("Mover coluna para esquerda"),
    );
    const itemDirPrimeiro = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')).find(
      (b) => b.textContent?.includes("Mover coluna para direita"),
    );
    expect(itemEsqPrimeiro?.disabled).toBe(true);
    expect(itemDirPrimeiro?.disabled).toBe(false);

    // Move primeira coluna para direita (índice 0 -> 1)
    await act(async () => {
      itemDirPrimeiro!.click();
    });
    expect(mockMoverColunaComHistorico).toHaveBeenCalledWith("Projetos/Quadro.md", "A Fazer", 0, 1);

    const nomesApos = Array.from(container.querySelectorAll<HTMLElement>(".ai-kanban-column-lane")).map(
      (lane) => lane.dataset.columnName,
    );
    expect(nomesApos).toEqual(["Em Andamento", "A Fazer", "Concluído"]);

    // Abre menu da última coluna ("Concluído"): direita desabilitada, esquerda habilitada
    await act(async () => {
      botoesMenu()[2].click();
    });
    const itemEsqUltimo = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')).find(
      (b) => b.textContent?.includes("Mover coluna para esquerda"),
    );
    const itemDirUltimo = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')).find(
      (b) => b.textContent?.includes("Mover coluna para direita"),
    );
    expect(itemEsqUltimo?.disabled).toBe(false);
    expect(itemDirUltimo?.disabled).toBe(true);

    await act(async () => {
      itemEsqUltimo!.click();
    });
    expect(mockMoverColunaComHistorico).toHaveBeenCalledWith("Projetos/Quadro.md", "Concluído", 2, 1);
  });
});

describe("A14 — statusVisualDaColuna", () => {
  it("prioriza o marcador done sobre qualquer nome de coluna", () => {
    expect(statusVisualDaColuna({ name: "Backlog", done: true })).toBe("concluido");
    expect(statusVisualDaColuna({ name: "Em andamento", done: true })).toBe("concluido");
    expect(statusVisualDaColuna({ name: "", done: true })).toBe("concluido");
  });

  it("reconhece colunas concluídas, em revisão, em andamento e backlog ignorando acentos e caixa", () => {
    expect(statusVisualDaColuna({ name: "Concluído" })).toBe("concluido");
    expect(statusVisualDaColuna({ name: "DONE" })).toBe("concluido");
    expect(statusVisualDaColuna({ name: "Entregue ao cliente" })).toBe("concluido");

    expect(statusVisualDaColuna({ name: "Revisão" })).toBe("revisao");
    expect(statusVisualDaColuna({ name: "Code Review" })).toBe("revisao");
    expect(statusVisualDaColuna({ name: "QA" })).toBe("revisao");
    expect(statusVisualDaColuna({ name: "Aguardando Aprovação" })).toBe("revisao");

    expect(statusVisualDaColuna({ name: "Em andamento" })).toBe("andamento");
    expect(statusVisualDaColuna({ name: "In Progress" })).toBe("andamento");
    expect(statusVisualDaColuna({ name: "Desenvolvimento" })).toBe("andamento");

    expect(statusVisualDaColuna({ name: "Backlog" })).toBe("backlog");
    expect(statusVisualDaColuna({ name: "A fazer" })).toBe("backlog");
  });

  it("trata casos de borda (string vazia, espaços, falso positivo de QA e precedência)", () => {
    expect(statusVisualDaColuna({ name: "" })).toBe("backlog");
    expect(statusVisualDaColuna({ name: "   " })).toBe("backlog");
    expect(statusVisualDaColuna({ name: "Squad de produto" })).toBe("backlog");
    expect(statusVisualDaColuna({ name: "Qualidade" })).toBe("backlog");
    expect(statusVisualDaColuna({ name: "Revisão concluída" })).toBe("concluido");
    expect(statusVisualDaColuna({ name: "Validação em andamento" })).toBe("revisao");
  });
});
