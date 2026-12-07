import { beforeEach, describe, expect, it, vi } from "vitest";
import { historicoApp } from "../../historico/historicoAcoes";

vi.mock("./apiKanban", async (importOriginal) => {
  const original = await importOriginal<typeof import("./apiKanban")>();
  return {
    ...original,
    kanbanAnexar: vi.fn(async () => ({})),
    kanbanLerAnexo: vi.fn(async () => new ArrayBuffer(2)),
    kanbanRemoverAnexo: vi.fn(async () => ({})),
    kanbanArquivarTicket: vi.fn(async () => ({})),
    kanbanAtualizarTicket: vi.fn(async () => ({})),
    kanbanChecklist: vi.fn(async () => ({ checklists: [] })),
    kanbanColunaConcluida: vi.fn(async () => ({})),
    kanbanMoverCard: vi.fn(async () => ({})),
    kanbanMoverColuna: vi.fn(async () => ({})),
    kanbanRestaurarTicket: vi.fn(async () => ({})),
  };
});

import { definirAdaptadorIpc } from "../../transporte/ipc";
import * as api from "./apiKanban";
import {
  anexarComHistorico,
  arquivarTicketComHistorico,
  atualizarTicketComHistorico,
  checklistComHistorico,
  contextoDoQuadro,
  inversoPatchTicket,
  moverCardComHistorico,
  moverColunaComHistorico,
  removerAnexoComHistorico,
  rotuloPatchTicket,
} from "./acoesKanban";
import type { Ticket } from "./apiKanban";

const CTX = contextoDoQuadro("Quadro.md");

function ticket(extra: Partial<Ticket> = {}): Ticket {
  return {
    fileTitle: "T-1",
    filePath: "cards/T-1.md",
    title: "Título",
    status: "A Fazer",
    labels: ["a"],
    members: ["ana"],
    customFields: { x: 1 },
    description: "texto",
    checklists: [],
    comments: [],
    activity: [],
    attachments: [],
    links: [],
    notes: [],
    kanbans: [],
    logs: [],
    skills: [],
    ...extra,
  };
}

beforeEach(() => {
  historicoApp.limpar();
  historicoApp.ativarContexto(CTX);
  vi.clearAllMocks();
});

describe("inversos de edição", () => {
  it("patch unificado: devolve os valores anteriores dos campos padrão e estendidos", () => {
    const antes = ticket({ dates: { due: "2026-01-01", completed: true }, coverColor: "#fff" });
    expect(
      inversoPatchTicket(antes, {
        titulo: "Novo",
        status: "Feito",
        descricao: "n",
        concluido: false,
        etiquetas: ["b"],
        capa: "",
        datas: {},
      }),
    ).toEqual({
      titulo: "Título",
      status: "A Fazer",
      descricao: "texto",
      concluido: true,
      etiquetas: ["a"],
      capa: "#fff",
      datas: { due: "2026-01-01", completed: true },
    });
    expect(inversoPatchTicket(ticket(), { assignee: "x", agentModel: "m" })).toEqual({
      assignee: "",
      agentModel: "",
    });
  });

  it("patch unificado: contexto e regras volta ao texto anterior ou vazio", () => {
    expect(inversoPatchTicket(ticket({ contextRules: "regra" }), { contextoRegras: "outra" })).toEqual({
      contextoRegras: "regra",
    });
    expect(inversoPatchTicket(ticket(), { contextoRegras: "nova" })).toEqual({ contextoRegras: "" });
    expect(rotuloPatchTicket({ contextoRegras: "x" })).toBe("editar contexto e regras");
    expect(rotuloPatchTicket({ status: "Feito" })).toBe("mudar status");
    expect(rotuloPatchTicket({ concluido: true }, true)).toBe("reabrir card");
    expect(rotuloPatchTicket({ concluido: true }, false)).toBe("concluir card");
  });
});

describe("ações com histórico", () => {
  it("editar campos estendidos: desfaz e refaz chamando kanbanAtualizarTicket com os valores certos", async () => {
    const antes = ticket();
    await atualizarTicketComHistorico(antes, "Quadro.md", { etiquetas: ["b"] });
    expect(historicoApp.proximoRotulo(CTX)).toBe("alterar etiquetas");
    await historicoApp.desfazer(CTX);
    expect(api.kanbanAtualizarTicket).toHaveBeenLastCalledWith("cards/T-1.md", "Quadro.md", { etiquetas: ["a"] });
    await historicoApp.refazer(CTX);
    expect(api.kanbanAtualizarTicket).toHaveBeenLastCalledWith("cards/T-1.md", "Quadro.md", { etiquetas: ["b"] });
  });

  it("editar campos padrão e mistos: concluir vira reabrir ao desfazer e preserva status + assignee", async () => {
    await atualizarTicketComHistorico(ticket(), "Quadro.md", { concluido: true });
    expect(historicoApp.proximoRotulo(CTX)).toBe("concluir card");
    await historicoApp.desfazer(CTX);
    expect(api.kanbanAtualizarTicket).toHaveBeenLastCalledWith("cards/T-1.md", "Quadro.md", { concluido: false });

    await atualizarTicketComHistorico(ticket({ status: "Em Andamento", assignee: "ana" }), "Quadro.md", {
      status: "Feito",
      assignee: "bia",
    });
    await historicoApp.desfazer(CTX);
    expect(api.kanbanAtualizarTicket).toHaveBeenLastCalledWith("cards/T-1.md", "Quadro.md", {
      status: "Em Andamento",
      assignee: "ana",
    });
  });

  it("kanbanAtualizarTicket delega para kanban_editar_ticket, kanban_campos_ticket ou ambos conforme o patch", async () => {
    const original = (await vi.importActual<typeof import("./apiKanban")>("./apiKanban")).kanbanAtualizarTicket;
    const chamadas: Array<{ comando: string; argumentos?: Record<string, unknown> }> = [];
    definirAdaptadorIpc(async <T,>(comando: string, argumentos?: Record<string, unknown>) => {
      chamadas.push({ comando, argumentos });
      return ticket() as T;
    });
    try {
      await original("cards/T-1.md", "Quadro.md", { status: "Feito", titulo: "Novo" });
      await original("cards/T-1.md", "Quadro.md", { etiquetas: ["urgente"] });
      await original("cards/T-1.md", "Quadro.md", { concluido: true, assignee: "ana", capa: "#000" });

      expect(chamadas).toEqual([
        {
          comando: "kanban_editar_ticket",
          argumentos: { ticket: "cards/T-1.md", quadro: "Quadro.md", edicao: { status: "Feito", titulo: "Novo" } },
        },
        {
          comando: "kanban_campos_ticket",
          argumentos: { ticket: "cards/T-1.md", quadro: "Quadro.md", campos: { etiquetas: ["urgente"] } },
        },
        {
          comando: "kanban_editar_ticket",
          argumentos: { ticket: "cards/T-1.md", quadro: "Quadro.md", edicao: { concluido: true } },
        },
        {
          comando: "kanban_campos_ticket",
          argumentos: {
            ticket: "cards/T-1.md",
            quadro: "Quadro.md",
            campos: { capa: "#000", assignee: "ana" },
          },
        },
      ]);
    } finally {
      definirAdaptadorIpc();
    }
  });

  it("mover card volta à coluna e posição de origem", async () => {
    await moverCardComHistorico("Quadro.md", "id1", { coluna: "A", indice: 2 }, { coluna: "B", indice: 0 });
    await historicoApp.desfazer(CTX);
    expect(api.kanbanMoverCard).toHaveBeenLastCalledWith("Quadro.md", "id1", "A", 2);
    await historicoApp.refazer(CTX);
    expect(api.kanbanMoverCard).toHaveBeenLastCalledWith("Quadro.md", "id1", "B", 0);
  });

  it("mover coluna e arquivar", async () => {
    await moverColunaComHistorico("Quadro.md", "Col", 0, 3);
    await historicoApp.desfazer(CTX);
    expect(api.kanbanMoverColuna).toHaveBeenLastCalledWith("Quadro.md", "Col", 0);
    await arquivarTicketComHistorico("Quadro.md", "cards/T-1.md");
    await historicoApp.desfazer(CTX);
    expect(api.kanbanRestaurarTicket).toHaveBeenLastCalledWith("Quadro.md", "cards/T-1.md");
  });

  it("não registra nada quando a API falha", async () => {
    vi.mocked(api.kanbanMoverCard).mockRejectedValueOnce(new Error("falhou"));
    await expect(
      moverCardComHistorico("Quadro.md", "id1", { coluna: "A", indice: 0 }, { coluna: "B", indice: 0 }),
    ).rejects.toThrow("falhou");
    expect(historicoApp.podeDesfazer(CTX)).toBe(false);
  });

  it("sem contexto ativo, a ação roda mas não entra na pilha", async () => {
    historicoApp.desativarContexto(CTX);
    await moverColunaComHistorico("Quadro.md", "Col", 0, 1);
    expect(historicoApp.podeDesfazer(CTX)).toBe(false);
  });

  it("checklist: remover é desfeito refazendo a lista", async () => {
    const itens = [
      { id: "1", text: "um", completed: true },
      { id: "2", text: "dois", completed: false },
    ];
    vi.mocked(api.kanbanChecklist).mockResolvedValueOnce(ticket({ checklists: [itens[1]] }));
    await checklistComHistorico(ticket({ checklists: itens }), "remover", "0");
    vi.mocked(api.kanbanChecklist).mockClear();
    await historicoApp.desfazer(CTX);
    expect(vi.mocked(api.kanbanChecklist).mock.calls.map((c) => c.slice(1, 3))).toEqual([
      ["limpar", "0"],
      ["adicionar", "um"],
      ["adicionar", "dois"],
      ["alternar", "0"],
    ]);
  });

  it("checklist: adicionar é desfeito removendo o último item", async () => {
    await checklistComHistorico(
      ticket({ checklists: [{ id: "1", text: "um", completed: false }] }),
      "adicionar",
      "novo",
    );
    await historicoApp.desfazer(CTX);
    expect(api.kanbanChecklist).toHaveBeenLastCalledWith("cards/T-1.md", "remover", "1");
  });
});

describe("anexos com histórico (AIE-91)", () => {
  const arquivo = () => new File(["x"], "print.png", { type: "image/png" });

  it("anexar: desfazer apaga o anexo criado e refazer anexa de novo", async () => {
    vi.mocked(api.kanbanAnexar).mockResolvedValueOnce(
      ticket({ attachments: [{ name: "print.png", path: "anexos/print.png" }] }),
    );
    await anexarComHistorico("cards/T-1.md", "Quadro.md", arquivo(), []);
    expect(historicoApp.proximoRotulo(CTX)).toBe("anexar arquivo");

    await historicoApp.desfazer(CTX);
    expect(api.kanbanRemoverAnexo).toHaveBeenLastCalledWith("cards/T-1.md", "anexos/print.png");

    vi.mocked(api.kanbanAnexar).mockResolvedValueOnce(
      ticket({ attachments: [{ name: "print.png", path: "anexos/print-2.png" }] }),
    );
    await historicoApp.refazer(CTX);
    expect(api.kanbanAnexar).toHaveBeenCalledTimes(2);

    // Depois de refeito, desfazer apaga o anexo novo.
    await historicoApp.desfazer(CTX);
    expect(api.kanbanRemoverAnexo).toHaveBeenLastCalledWith("cards/T-1.md", "anexos/print-2.png");
  });

  it("remover: desfazer recria o anexo com o conteúdo guardado", async () => {
    await removerAnexoComHistorico("cards/T-1.md", "Quadro.md", { name: "doc.pdf", path: "anexos/doc.pdf" });
    expect(api.kanbanRemoverAnexo).toHaveBeenCalledWith("cards/T-1.md", "anexos/doc.pdf");
    await historicoApp.desfazer(CTX);
    const reanexado = vi.mocked(api.kanbanAnexar).mock.calls[0][2];
    expect(reanexado.name).toBe("doc.pdf");
    expect(reanexado.size).toBe(2);
  });

  it("remover sem conseguir ler o arquivo não registra no histórico", async () => {
    vi.mocked(api.kanbanLerAnexo).mockRejectedValueOnce(new Error("sumiu"));
    await removerAnexoComHistorico("cards/T-1.md", "Quadro.md", { name: "a.png", path: "anexos/a.png" });
    expect(historicoApp.podeDesfazer(CTX)).toBe(false);
  });
});
