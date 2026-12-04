import { describe, expect, it } from "vitest";
import type { Ticket } from "../apiKanban";
import { prefixoDaChave, resumoDaAtualizacaoJira, resumoDaImportacao } from "./jira";

function ticketBase(parcial: Partial<Ticket> = {}): Ticket {
  return {
    fileTitle: "Ticket",
    filePath: "Cards/Ticket.md",
    status: "Backlog",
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
    ...parcial,
  };
}

describe("jira", () => {
  it("resumo da importação do Jira", () => {
    const criado = ticketBase({
      filePath: "Cards/ATL-10 - Bug.md",
      key: "ATL-10",
      jira: { key: "ATL-10", instance: "Globex", url: "https://globex.atlassian.net/browse/ATL-10" },
    });
    expect(
      resumoDaImportacao({
        created: [criado],
        existing: [],
        failed: 0,
        total: 1,
      }),
    ).toEqual({
      mensagem: "Ticket ATL-10 importado do Jira.",
      tipo: "sucesso",
      abrirTicketCaminho: null,
    });

    const existente = ticketBase({
      filePath: "Cards/ATL-11 - Existente.md",
      key: "ATL-11",
      jira: { key: "ATL-11", instance: "Globex", url: "https://globex.atlassian.net/browse/ATL-11" },
    });
    expect(
      resumoDaImportacao({
        created: [],
        existing: [existente],
        failed: 0,
        total: 1,
      }),
    ).toEqual({
      mensagem: "O ticket ATL-11 já está no quadro. Abrindo o card.",
      tipo: "info",
      abrirTicketCaminho: "Cards/ATL-11 - Existente.md",
    });

    expect(
      resumoDaImportacao({
        created: [criado, ticketBase({ key: "ATL-12" })],
        existing: [],
        failed: 0,
        total: 2,
      }),
    ).toEqual({
      mensagem: "2 tickets importados do Jira.",
      tipo: "sucesso",
      abrirTicketCaminho: null,
    });

    expect(
      resumoDaImportacao({
        created: [criado, ticketBase({ key: "ATL-12" })],
        existing: [existente],
        failed: 1,
        total: 4,
      }),
    ).toEqual({
      mensagem: "2 importados, 1 já estavam no quadro, 1 com erro.",
      tipo: "aviso",
      abrirTicketCaminho: null,
    });

    expect(
      resumoDaImportacao({
        created: [],
        existing: [],
        failed: 2,
        total: 2,
      }),
    ).toEqual({
      mensagem: null,
      tipo: "info",
      abrirTicketCaminho: null,
    });
  });

  it("resumo da atualização do Jira no quadro", () => {
    expect(resumoDaAtualizacaoJira({ updated: 0, failed: [] })).toEqual({
      mensagem: "Este quadro não tem tickets do Jira.",
      tipo: "info",
    });

    expect(resumoDaAtualizacaoJira({ updated: 1, failed: [] })).toEqual({
      mensagem: "1 ticket atualizado do Jira.",
      tipo: "sucesso",
    });

    expect(resumoDaAtualizacaoJira({ updated: 3, failed: [] })).toEqual({
      mensagem: "3 tickets atualizados do Jira.",
      tipo: "sucesso",
    });

    expect(
      resumoDaAtualizacaoJira({
        updated: 2,
        failed: [
          { key: "A-1", error: "404" },
          { key: "A-2", error: "401" },
          { key: "A-3", error: "500" },
          { key: "A-4", error: "500" },
          { key: "A-5", error: "500" },
          { key: "A-6", error: "500" },
        ],
      }),
    ).toEqual({
      mensagem: "2 atualizados, 6 com erro: A-1, A-2, A-3, A-4, A-5, ...",
      tipo: "aviso",
      duracaoMs: 10000,
    });
  });

  it("extrai prefixo da chave Jira", () => {
    expect(prefixoDaChave("atl-437")).toBe("ATL");
    expect(prefixoDaChave("MY_PROJ-12")).toBe("MY_PROJ");
  });
});
