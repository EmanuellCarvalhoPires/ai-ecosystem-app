import { describe, expect, it } from "vitest";
import type { Card, Ticket } from "../apiKanban";
import {
  cardPassaNoFiltro,
  contarFiltrosAtivos,
  criarFiltroVazio,
  estaFiltrando,
  type FiltroBoard,
} from "./filtroBoard";

function criarTicket(parcial: Partial<Ticket> = {}): Ticket {
  return {
    fileTitle: "Ticket",
    filePath: "Tickets/Ticket.md",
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

function criarCard(parcial: Partial<Card> = {}): Card {
  return {
    id: "c1",
    rawText: "- [ ] Card",
    title: "Card",
    isTicket: false,
    ...parcial,
  };
}

function filtroCom(parcial: Partial<FiltroBoard>): FiltroBoard {
  return { ...criarFiltroVazio(), ...parcial };
}

describe("filtroBoard", () => {
  it("filtro de texto ignora maiúsculas e acentos", () => {
    const card = criarCard({
      id: "t1",
      isTicket: true,
      key: "PROJ-42",
      title: "Revisão de autenticação",
      ticketData: criarTicket({
        key: "PROJ-42",
        title: "Revisão de autenticação",
        labels: ["Documentação", "Urgente"],
        members: ["João Silva"],
      }),
    });
    const cardSimples = criarCard({ id: "s1", title: "Comprar café" });

    expect(cardPassaNoFiltro(card, filtroCom({ consulta: "REVISAO autenticacao" }))).toBe(true);
    expect(cardPassaNoFiltro(card, filtroCom({ consulta: "proj-42" }))).toBe(true);
    expect(cardPassaNoFiltro(card, filtroCom({ consulta: "documentacao" }))).toBe(true);
    expect(cardPassaNoFiltro(card, filtroCom({ consulta: "joao" }))).toBe(true);
    expect(cardPassaNoFiltro(card, filtroCom({ consulta: "revisao inexistente" }))).toBe(false);
    expect(cardPassaNoFiltro(cardSimples, filtroCom({ consulta: "CAFE" }))).toBe(true);
    expect(cardPassaNoFiltro(cardSimples, filtroCom({ consulta: "revisao" }))).toBe(false);
  });

  it("filtro combina as opções do plugin", () => {
    const hoje = new Date(2026, 10, 18, 12, 0, 0); // 2026-11-18 local

    const atrasado = criarCard({
      id: "atrasado",
      isTicket: true,
      ticketData: criarTicket({
        title: "Corrigir login",
        labels: ["Bug"],
        members: ["Ana"],
        dates: { due: "2026-11-15", completed: false },
      }),
    });

    const venceHoje = criarCard({
      id: "hoje",
      isTicket: true,
      ticketData: criarTicket({
        title: "Publicar release",
        labels: ["Feature"],
        members: ["Bruno"],
        dates: { due: "2026-11-18", completed: false },
      }),
    });

    const venceSemana = criarCard({
      id: "semana",
      isTicket: true,
      ticketData: criarTicket({
        title: "Revisar PR",
        labels: ["Melhoria"],
        members: ["Ana"],
        dates: { due: "2026-11-23", completed: false },
      }),
    });

    const concluidoAtrasado = criarCard({
      id: "concluido",
      isTicket: true,
      ticketData: criarTicket({
        title: "Tarefa já fechada",
        labels: ["Bug"],
        members: ["Ana"],
        dates: { due: "2026-11-10", completed: true },
      }),
    });

    const semPrazo = criarCard({
      id: "sem-prazo",
      isTicket: true,
      ticketData: criarTicket({
        title: "Backlog futuro",
        labels: ["Bug"],
        members: ["Ana"],
      }),
    });

    // Etiquetas (OR dentro do grupo) + membros + somenteNaoConcluidos + prazos (AND entre grupos)
    const filtro = filtroCom({
      etiquetas: new Set(["Bug", "Feature"]),
      membros: new Set(["Ana"]),
      prazos: new Set(["atrasado", "semana"]),
      somenteNaoConcluidos: true,
    });

    expect(contarFiltrosAtivos(filtro)).toBe(6);
    expect(estaFiltrando(filtro)).toBe(true);

    expect(cardPassaNoFiltro(atrasado, filtro, hoje)).toBe(true);
    expect(cardPassaNoFiltro(venceHoje, filtro, hoje)).toBe(false); // membro Bruno, prazo hoje
    expect(cardPassaNoFiltro(venceSemana, filtro, hoje)).toBe(false); // etiqueta Melhoria
    expect(cardPassaNoFiltro(concluidoAtrasado, filtro, hoje)).toBe(false); // concluído e overdue=complete
    expect(cardPassaNoFiltro(semPrazo, filtro, hoje)).toBe(false); // sem data

    // Filtro "hoje" e "semana" (venceHoje casa ambos; semPrazo só casa "sem_data")
    expect(cardPassaNoFiltro(venceHoje, filtroCom({ prazos: new Set(["hoje"]) }), hoje)).toBe(true);
    expect(cardPassaNoFiltro(venceHoje, filtroCom({ prazos: new Set(["semana"]) }), hoje)).toBe(true);
    expect(cardPassaNoFiltro(venceSemana, filtroCom({ prazos: new Set(["semana"]) }), hoje)).toBe(true);
    expect(cardPassaNoFiltro(semPrazo, filtroCom({ prazos: new Set(["sem_data"]) }), hoje)).toBe(true);

    // Busca textual não soma em contarFiltrosAtivos, mas ativa estaFiltrando
    const soBusca = filtroCom({ consulta: "login" });
    expect(contarFiltrosAtivos(soBusca)).toBe(0);
    expect(estaFiltrando(soBusca)).toBe(true);
  });
});
