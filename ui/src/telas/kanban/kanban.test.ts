import { describe, expect, it } from "vitest";
import type { Card, Coluna, Quadro, Ticket } from "./apiKanban";
import {
  cardConcluido,
  filtrarLinhas,
  formatarPrazoCurto,
  indiceDestinoAposRemocao,
  linhasDaLista,
  linkDeColuna,
  mesclarQuadro,
  moverCardNoQuadro,
  progressoChecklist,
  textoContagemColuna,
  validarPrazo,
  wikilinkDoCard,
} from "./kanban";

function ticket(parcial: Partial<Ticket>): Ticket {
  return {
    fileTitle: "Nota",
    filePath: "Tickets/Nota.md",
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
    ...parcial,
  };
}

function card(parcial: Partial<Card>): Card {
  return { id: "legacy_0", rawText: "", title: "", isTicket: false, ...parcial };
}

function quadro(): Quadro {
  return {
    filePath: "Projetos/Quadro.md",
    title: "Quadro",
    columns: [
      {
        id: "a-fazer",
        name: "A Fazer",
        cards: [
          card({
            id: "ticket_Nota",
            title: "Título do card",
            key: "KB-9",
            isTicket: true,
            notePath: "Tickets/Nota",
            ticketData: ticket({
              key: "PROJ-1",
              title: "Revisão do contrato",
              labels: ["Urgente"],
              dates: { due: "2026-12-01" },
            }),
          }),
        ],
      },
      { id: "feito", name: "Feito", done: true, cards: [card({ id: "legacy_1", title: "simples" })] },
    ],
    archived: [],
    frontmatter: {},
    rawContent: "",
  };
}

describe("kanban", () => {
  it("mover para baixo na mesma coluna desconta o próprio card", () => {
    expect(indiceDestinoAposRemocao("A", 0, "A", 3)).toBe(2);
  });

  it("mover para cima na mesma coluna mantém o índice", () => {
    expect(indiceDestinoAposRemocao("A", 3, "A", 1)).toBe(1);
  });

  it("mover entre colunas não desconta", () => {
    expect(indiceDestinoAposRemocao("A", 0, "B", 3)).toBe(3);
  });

  it("linhas da lista usam os dados do ticket quando há", () => {
    const linhas = linhasDaLista(quadro());
    expect(linhas).toEqual([
      {
        idCard: "ticket_Nota",
        coluna: "A Fazer",
        chave: "PROJ-1",
        titulo: "Revisão do contrato",
        etiquetas: ["Urgente"],
        prazo: "2026-12-01",
        concluido: false,
        notePath: "Tickets/Nota",
      },
      {
        idCard: "legacy_1",
        coluna: "Feito",
        chave: null,
        titulo: "simples",
        etiquetas: [],
        prazo: null,
        concluido: true,
        notePath: null,
      },
    ]);
  });

  it("filtro ignora maiúsculas e acentos", () => {
    const linhas = linhasDaLista(quadro());
    expect(filtrarLinhas(linhas, "REVISAO").map((l) => l.idCard)).toEqual(["ticket_Nota"]);
    expect(filtrarLinhas(linhas, "proj-1").map((l) => l.idCard)).toEqual(["ticket_Nota"]);
    expect(filtrarLinhas(linhas, "urgente").map((l) => l.idCard)).toEqual(["ticket_Nota"]);
    expect(filtrarLinhas(linhas, "  ")).toHaveLength(2);
    expect(filtrarLinhas(linhas, "nada")).toEqual([]);
  });

  it("progresso do checklist", () => {
    expect(
      progressoChecklist([
        { id: "1", text: "a", completed: true },
        { id: "2", text: "b", completed: false },
        { id: "3", text: "c", completed: true },
      ]),
    ).toEqual({ feitos: 2, total: 3 });
    expect(progressoChecklist([])).toEqual({ feitos: 0, total: 0 });
  });

  it("formata prazo ISO para DD/MM/AAAA", () => {
    expect(formatarPrazoCurto("2026-12-25")).toBe("25/12/2026");
    expect(formatarPrazoCurto("2026-01-05T10:00:00Z")).toBe("05/01/2026");
    expect(formatarPrazoCurto("")).toBe("");
    expect(formatarPrazoCurto(null)).toBe("");
  });

  it("valida intervalo do prazo (recusa anos fora de 1970..2100)", () => {
    expect(validarPrazo("")).toBeNull();
    expect(validarPrazo("2026-12-25")).toBeNull();
    expect(validarPrazo("0002-12-25")).toContain("1970 e 2100");
    expect(validarPrazo("2200-01-01")).toContain("1970 e 2100");
    expect(validarPrazo("2026-13-01")).toContain("válida");
    expect(validarPrazo("invalido")).toContain("AAAA-MM-DD");
  });

  it("detecta card concluído por ticket, checkbox Markdown ou coluna concluída", () => {
    expect(cardConcluido(card({ rawText: "- [x] feito" }), false)).toBe(true);
    expect(cardConcluido(card({ rawText: "- [ ] aberto" }), true)).toBe(true);
    expect(
      cardConcluido(
        card({
          isTicket: true,
          ticketData: ticket({ dates: { completed: false } }),
        }),
        true,
      ),
    ).toBe(false);
    expect(
      cardConcluido(
        card({
          isTicket: true,
          ticketData: ticket({ dates: { completed: true } }),
        }),
        false,
      ),
    ).toBe(true);
  });

  it("monta wikilink do card e link de coluna", () => {
    expect(
      wikilinkDoCard(
        card({
          isTicket: true,
          notePath: "AIE-1 Teste.md",
          title: "Teste [novo]",
        }),
      ),
    ).toBe("[[AIE-1 Teste|Teste (novo)]]");
    expect(wikilinkDoCard(card({ isTicket: false, title: "Card simples" }))).toBe("Card simples");
    expect(linkDeColuna("Projetos/Quadro.md", "Em andamento")).toBe("[[Projetos/Quadro#Em andamento|Em andamento]]");
  });

  it("contagem da coluna reflete o filtro ativo", () => {
    const col: Coluna = {
      id: "c1",
      name: "Lista",
      cards: [card({ id: "a" }), card({ id: "b" }), card({ id: "c" })],
    };
    const visiveis = new Set(["a", "c"]);
    expect(textoContagemColuna(col, visiveis, false)).toBe("3");
    expect(textoContagemColuna(col, visiveis, true)).toBe("2 de 3");
  });
});

function quadroDe(colunas: Record<string, string[]>): Quadro {
  return {
    filePath: "Q.md",
    title: "Q",
    columns: Object.entries(colunas).map(([nome, ids]) => ({
      id: nome,
      name: nome,
      cards: ids.map((id) => card({ id, title: id, isTicket: true, ticketData: ticket({ status: nome }) })),
    })),
    archived: [],
    frontmatter: {},
    rawContent: "",
  };
}

const ids = (q: Quadro, coluna: string) => q.columns.find((c) => c.name === coluna)?.cards.map((c) => c.id);

describe("moverCardNoQuadro (AIE-208)", () => {
  it("move para outra coluna na posição pedida e atualiza o status do ticket", () => {
    const q = quadroDe({ A: ["1", "2"], B: ["3"] });
    const novo = moverCardNoQuadro(q, "1", "b", 0);
    expect(ids(novo!, "A")).toEqual(["2"]);
    expect(ids(novo!, "B")).toEqual(["1", "3"]);
    expect(novo!.columns[1].cards[0].ticketData?.status).toBe("B");
    expect(ids(q, "A")).toEqual(["1", "2"]); // não muda o original
  });

  it("reordena na mesma coluna e limita o índice ao tamanho", () => {
    const q = quadroDe({ A: ["1", "2", "3"] });
    expect(ids(moverCardNoQuadro(q, "1", "A", 99)!, "A")).toEqual(["2", "3", "1"]);
  });

  it("mantém a referência das colunas e cards que não mudaram", () => {
    const q = quadroDe({ A: ["1"], B: ["2"], C: ["3"] });
    const novo = moverCardNoQuadro(q, "1", "B", 1)!;
    expect(novo.columns[2]).toBe(q.columns[2]);
    expect(novo.columns[1].cards[0]).toBe(q.columns[1].cards[0]);
  });

  it("devolve null para card ou coluna inexistente", () => {
    const q = quadroDe({ A: ["1"] });
    expect(moverCardNoQuadro(q, "x", "A", 0)).toBeNull();
    expect(moverCardNoQuadro(q, "1", "Z", 0)).toBeNull();
  });
});

describe("mesclarQuadro (AIE-208)", () => {
  it("quadro igual devolve o atual (nada é refeito na tela)", () => {
    const atual = quadroDe({ A: ["1", "2"], B: ["3"] });
    const novo = JSON.parse(JSON.stringify(atual)) as Quadro;
    expect(mesclarQuadro(atual, novo)).toBe(atual);
  });

  it("reaproveita colunas e cards iguais e troca só o que mudou", () => {
    const atual = quadroDe({ A: ["1", "2"], B: ["3"] });
    const novo = JSON.parse(JSON.stringify(atual)) as Quadro;
    novo.columns[1].cards[0].title = "novo título";
    const mesclado = mesclarQuadro(atual, novo);
    expect(mesclado).not.toBe(atual);
    expect(mesclado.columns[0]).toBe(atual.columns[0]);
    expect(mesclado.columns[1].cards[0].title).toBe("novo título");
  });

  it("card que mudou de coluna entra na nova posição", () => {
    const atual = quadroDe({ A: ["1", "2"], B: ["3"] });
    const novo = quadroDe({ A: ["2"], B: ["1", "3"] });
    const mesclado = mesclarQuadro(atual, novo);
    expect(ids(mesclado, "A")).toEqual(["2"]);
    expect(ids(mesclado, "B")).toEqual(["1", "3"]);
    expect(mesclado.columns[0].cards[0]).toBe(atual.columns[0].cards[1]);
  });
});
