import { describe, expect, it } from "vitest";
import type { EventoToolMcp } from "../../api";
import type { Quadro } from "./apiKanban";
import {
  corCssDoAgente,
  ehAutorAgente,
  eventoPertenceAoQuadro,
  localizarCardDoEvento,
  modoAnimacaoParaTool,
  rotuloAcaoCard,
} from "./identidadeAgente";

const quadroExemplo: Quadro = {
  filePath: "Projetos/AI Ecosystem.md",
  title: "AI Ecosystem",
  columns: [
    {
      id: "col-1",
      name: "Em Andamento",
      cards: [
        {
          id: "ticket_AIE-21 Animacoes",
          rawText: "- [ ] [[AIE-21 Animacoes]]",
          title: "Animacoes",
          key: "AIE-21",
          isTicket: true,
          notePath: "Projetos/Cards/AIE-21 Animacoes.md",
          ticketData: {
            fileTitle: "AIE-21 Animacoes",
            filePath: "Projetos/Cards/AIE-21 Animacoes.md",
            title: "Animacoes",
            key: "AIE-21",
            status: "Em Andamento",
            labels: [],
            members: ["Pessoa"],
            assignee: "Claude",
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
  ],
  archived: [],
  frontmatter: {},
  rawContent: "",
};

function eventoBase(parcial: Partial<EventoToolMcp>): EventoToolMcp {
  return {
    id: "ev-1",
    fase: "inicio",
    agente: "Claude Code",
    agenteId: "claude-code",
    sessao: "sess-1",
    tool: "kanban_update_ticket",
    categoria: "kanban",
    ...parcial,
  };
}

describe("identidadeAgente", () => {
  it("mapeia cada família para sua variável CSS de cor do tema", () => {
    expect(corCssDoAgente("Claude")).toBe("var(--cor-agente-claude)");
    expect(corCssDoAgente("Gemini")).toBe("var(--cor-agente-gemini)");
    expect(corCssDoAgente("Antigravity")).toBe("var(--cor-agente-antigravity)");
    expect(corCssDoAgente("Outro Modelo")).toBe("var(--cor-agente-outro)");
  });

  it("distingue autores agentes de membros humanos sem misturar", () => {
    expect(ehAutorAgente("Claude")).toBe(true);
    expect(ehAutorAgente("Gemini")).toBe(true);
    expect(ehAutorAgente("Antigravity")).toBe(true);
    expect(ehAutorAgente("Claude Sonnet")).toBe(true);
    expect(ehAutorAgente("AgenteX", "AgenteX")).toBe(true);
    expect(ehAutorAgente("Pessoa", "Claude")).toBe(false);
    expect(ehAutorAgente("Usuário")).toBe(false);
  });

  it("classifica modos de animação por tool MCP do Kanban", () => {
    expect(modoAnimacaoParaTool("kanban_add_comment")).toBe("comentando");
    expect(modoAnimacaoParaTool("kanban_update_ticket")).toBe("editando");
    expect(modoAnimacaoParaTool("kanban_get_ticket")).toBe("destaque");
    expect(modoAnimacaoParaTool("kanban_list_boards")).toBeNull();
    expect(rotuloAcaoCard("Claude Code", "comentando")).toBe("Claude comentando...");
  });

  it("localiza o card e valida se o evento pertence apenas ao quadro aberto", () => {
    const evPorChave = eventoBase({ caminhoTicket: "AIE-21" });
    expect(localizarCardDoEvento(evPorChave, quadroExemplo)).toEqual({
      cardId: "ticket_AIE-21 Animacoes",
      coluna: "Em Andamento",
    });
    expect(eventoPertenceAoQuadro(evPorChave, "Projetos/AI Ecosystem.md", quadroExemplo)).toBe(true);

    const evOutroQuadro = eventoBase({
      caminhoQuadro: "Projetos/Outro Quadro.md",
      caminhoTicket: "OUT-9",
    });
    expect(eventoPertenceAoQuadro(evOutroQuadro, "Projetos/AI Ecosystem.md", quadroExemplo)).toBe(false);

    const evNaoKanban = eventoBase({ categoria: "busca", tool: "search" });
    expect(eventoPertenceAoQuadro(evNaoKanban, "Projetos/AI Ecosystem.md", quadroExemplo)).toBe(false);
  });
});
