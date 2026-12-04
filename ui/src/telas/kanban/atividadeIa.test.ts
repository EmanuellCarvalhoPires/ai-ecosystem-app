import { describe, expect, it } from "vitest";
import type { AtividadeLog } from "./apiKanban";
import {
  DURACAO_REALCE_MOVER_MS,
  DURACAO_REALCE_MS,
  GRACA_LOG_MS,
  LIMITE_TOOL_EM_EXECUCAO_MS,
  MAX_ANIMACOES_COMPLETAS,
  SELO_CONCLUSAO_MS,
  SEM_LOG_MS,
  algumLogAtivo,
  assinaturaEstados,
  avaliarTratativa,
  chavesNovas,
  derivarEstados,
  detectarEfeitosCard,
  estadoVisivel,
  logsAtivosPorCard,
  logsParaConsultar,
  registrarEventoTratativa,
  temEfeito,
  tratativaExpirada,
  type EventoTratativa,
  type Tratativa,
} from "./atividadeIa";
import { modoAnimacaoParaTool } from "./identidadeAgente";

const T0 = 1_000_000;

function evento(tool: string, fase: "inicio" | "fim"): EventoTratativa {
  return { tool, fase, agente: "Claude Code", modo: modoAnimacaoParaTool(tool) };
}

function aberta(agora = T0): Tratativa {
  return registrarEventoTratativa(undefined, evento("kanban_update_ticket", "fim"), agora);
}

describe("duração dos realces", () => {
  it("fica bem mais longa que os 2,2 s de antes", () => {
    expect(DURACAO_REALCE_MS).toBeGreaterThan(2_200 * 2);
    expect(DURACAO_REALCE_MOVER_MS).toBeGreaterThanOrEqual(DURACAO_REALCE_MS);
  });
});

describe("registrarEventoTratativa", () => {
  it("tool de escrita abre uma tratativa sustentada", () => {
    const t = aberta();
    expect(t.sustentada).toBe(true);
    expect(t.fimMs).toBeNull();
    expect(t.realce?.modo).toBe("movendo");
    expect(t.realce?.ateMs).toBe(T0 + DURACAO_REALCE_MOVER_MS);
  });

  it("tool só de leitura não abre tratativa sustentada", () => {
    const t = registrarEventoTratativa(undefined, evento("kanban_get_ticket", "fim"), T0);
    expect(t.sustentada).toBe(false);
    expect(t.realce?.ateMs).toBe(T0 + DURACAO_REALCE_MS);
  });

  it("a leitura não tira a tratativa sustentada que já existe", () => {
    const base = aberta();
    const t = registrarEventoTratativa(base, evento("kanban_get_ticket", "fim"), T0 + 1_000);
    expect(t.sustentada).toBe(true);
    expect(t.ultimoEventoMs).toBe(T0 + 1_000);
  });

  it("comentário em execução mostra o modo comentando até o aviso de fim", () => {
    const t = registrarEventoTratativa(undefined, evento("kanban_add_comment", "inicio"), T0);
    expect(t.emExecucao).toBe(true);
    expect(estadoVisivel(t, T0 + 500)?.modo).toBe("comentando");
    const fim = registrarEventoTratativa(t, evento("kanban_add_comment", "fim"), T0 + 800);
    expect(fim.emExecucao).toBe(false);
    expect(estadoVisivel(fim, T0 + 900)?.modo).toBe("destaque");
  });

  it("uma tool nova reabre a tratativa que já tinha terminado", () => {
    const encerrada: Tratativa = { ...aberta(), fimMs: T0 + 5, motivoFim: "log" };
    const reaberta = registrarEventoTratativa(encerrada, evento("kanban_add_comment", "inicio"), T0 + 10);
    expect(reaberta.fimMs).toBeNull();
    expect(reaberta.vistoLogAtivoMs).toBeNull();
  });
});

describe("avaliarTratativa: gatilho pelo log vinculado", () => {
  it("com o log ativo, o card segue trabalhando muito além do tempo sem log", () => {
    let t = aberta();
    const muitoDepois = T0 + SEM_LOG_MS * 5;
    t = avaliarTratativa(t, true, muitoDepois);
    expect(t.fimMs).toBeNull();
    expect(estadoVisivel(t, muitoDepois)?.modo).toBe("trabalhando");
  });

  it("quando o log deixa de estar ativo, conclui depois da tolerância e mostra o selo", () => {
    let t = aberta();
    t = avaliarTratativa(t, true, T0 + 30_000);
    // Dentro da tolerância ainda segue ligada.
    t = avaliarTratativa(t, false, T0 + 30_000 + GRACA_LOG_MS - 1);
    expect(t.fimMs).toBeNull();
    // Passada a tolerância, termina com motivo log.
    const fim = T0 + 30_000 + GRACA_LOG_MS + 1;
    t = avaliarTratativa(t, false, fim);
    expect(t.fimMs).toBe(fim);
    expect(t.motivoFim).toBe("log");
    expect(estadoVisivel(t, fim + 100)?.modo).toBe("concluido");
    expect(estadoVisivel(t, fim + SELO_CONCLUSAO_MS)).toBeNull();
    expect(tratativaExpirada(t, fim + SELO_CONCLUSAO_MS - 1)).toBe(false);
    expect(tratativaExpirada(t, fim + SELO_CONCLUSAO_MS)).toBe(true);
  });

  it("um log que oscila entre leituras não encerra a tratativa", () => {
    let t = aberta();
    t = avaliarTratativa(t, true, T0 + 10_000);
    t = avaliarTratativa(t, false, T0 + 14_000);
    t = avaliarTratativa(t, true, T0 + 18_000);
    t = avaliarTratativa(t, false, T0 + 22_000);
    expect(t.fimMs).toBeNull();
  });

  it("sem log ativo, vale o tempo maior depois da última tool e some sem selo", () => {
    let t = aberta();
    t = avaliarTratativa(t, false, T0 + SEM_LOG_MS - 1);
    expect(t.fimMs).toBeNull();
    expect(estadoVisivel(t, T0 + SEM_LOG_MS - 1)?.modo).toBe("trabalhando");
    const fim = T0 + SEM_LOG_MS + 1;
    t = avaliarTratativa(t, false, fim);
    expect(t.motivoFim).toBe("tempo");
    expect(estadoVisivel(t, fim)).toBeNull();
    expect(tratativaExpirada(t, fim)).toBe(true);
  });

  it("cada tool nova renova o tempo sem log", () => {
    let t = aberta();
    t = registrarEventoTratativa(t, evento("kanban_add_comment", "fim"), T0 + SEM_LOG_MS - 10);
    t = avaliarTratativa(t, false, T0 + SEM_LOG_MS + 5_000);
    expect(t.fimMs).toBeNull();
  });

  it("tool em execução impede o fim por tempo, mas só até o limite", () => {
    let t = registrarEventoTratativa(undefined, evento("kanban_update_ticket", "inicio"), T0);
    t = avaliarTratativa(t, false, T0 + LIMITE_TOOL_EM_EXECUCAO_MS - 1);
    expect(t.fimMs).toBeNull();
    t = avaliarTratativa(t, false, T0 + SEM_LOG_MS + 1);
    expect(t.fimMs).not.toBeNull();
  });

  it("leitura isolada some quando o realce curto acaba", () => {
    let t = registrarEventoTratativa(undefined, evento("kanban_get_ticket", "fim"), T0);
    t = avaliarTratativa(t, false, T0 + DURACAO_REALCE_MS - 1);
    expect(t.fimMs).toBeNull();
    t = avaliarTratativa(t, false, T0 + DURACAO_REALCE_MS + 1);
    expect(t.motivoFim).toBe("tempo");
  });

  it("uma tratativa concluída não muda mais", () => {
    const concluida: Tratativa = { ...aberta(), fimMs: T0 + 1, motivoFim: "log" };
    expect(avaliarTratativa(concluida, true, T0 + 99)).toBe(concluida);
  });
});

describe("estadoVisivel", () => {
  it("mostra o realce enquanto vale e volta a trabalhando depois", () => {
    const t = aberta();
    expect(estadoVisivel(t, T0 + 1)?.modo).toBe("movendo");
    expect(estadoVisivel(t, T0 + 1)?.rotulo).toBe("Movido por Claude");
    const depois = estadoVisivel(t, T0 + DURACAO_REALCE_MOVER_MS + 1);
    expect(depois?.modo).toBe("trabalhando");
    expect(depois?.rotulo).toBe("Claude trabalhando");
  });
});

describe("derivarEstados: limite de cards animados", () => {
  it("só os mais recentes ficam com animação completa", () => {
    const mapa = new Map<string, Tratativa>();
    for (let i = 0; i < 10; i += 1) {
      mapa.set(`c${i}`, { ...aberta(T0 + i), realce: null });
    }
    const estados = derivarEstados(mapa, T0 + 100);
    const completas = [...estados.values()].filter((e) => e.intensidade === "completa");
    const leves = [...estados.values()].filter((e) => e.intensidade === "leve");
    expect(completas).toHaveLength(MAX_ANIMACOES_COMPLETAS);
    expect(leves).toHaveLength(4);
    // Os seis mais recentes (c4..c9) são os completos.
    expect(estados.get("c9")?.intensidade).toBe("completa");
    expect(estados.get("c4")?.intensidade).toBe("completa");
    expect(estados.get("c3")?.intensidade).toBe("leve");
  });

  it("o selo de conclusão não consome o limite e sempre é completo", () => {
    const mapa = new Map<string, Tratativa>();
    mapa.set("fim", { ...aberta(T0), fimMs: T0 + 10, motivoFim: "log" });
    mapa.set("a", { ...aberta(T0 + 5), realce: null });
    const estados = derivarEstados(mapa, T0 + 20, 1);
    expect(estados.get("fim")?.modo).toBe("concluido");
    expect(estados.get("fim")?.intensidade).toBe("completa");
    expect(estados.get("a")?.intensidade).toBe("completa");
  });

  it("a assinatura só muda quando algo visível muda", () => {
    const mapa = new Map<string, Tratativa>([["a", { ...aberta(), realce: null }]]);
    const um = assinaturaEstados(derivarEstados(mapa, T0 + 1_000));
    const dois = assinaturaEstados(derivarEstados(mapa, T0 + 2_000));
    expect(um).toBe(dois);
    mapa.set("b", { ...aberta(), realce: null });
    expect(assinaturaEstados(derivarEstados(mapa, T0 + 2_000))).not.toBe(um);
  });
});

describe("leitura dos logs vinculados", () => {
  const log = (nota: string, situacao: AtividadeLog["situacao"]): AtividadeLog => ({ nota, situacao });

  it("algumLogAtivo reconhece o log em andamento", () => {
    expect(algumLogAtivo([log("a", "finalizado"), log("b", "ativo")])).toBe(true);
    expect(algumLogAtivo([log("a", "parado"), log("b", "indisponivel")])).toBe(false);
    expect(algumLogAtivo([])).toBe(false);
  });

  it("só consulta os logs de cards com tratativa sustentada e em andamento", () => {
    const mapa = new Map<string, Tratativa>([
      ["ativo", aberta()],
      ["leitura", registrarEventoTratativa(undefined, evento("kanban_get_ticket", "fim"), T0)],
      ["fim", { ...aberta(), fimMs: T0, motivoFim: "log" }],
      ["semlog", aberta()],
    ]);
    const logs: Record<string, string[]> = {
      ativo: ["Logs/A.md", "Logs/A.md", "Logs/B.md"],
      leitura: ["Logs/C.md"],
      fim: ["Logs/D.md"],
      semlog: [],
    };
    const pedido = logsParaConsultar(mapa, (id) => logs[id] ?? []);
    expect([...pedido.keys()]).toEqual(["ativo"]);
    expect(pedido.get("ativo")).toEqual(["Logs/A.md", "Logs/B.md"]);
  });

  it("distribui o resultado: o card fica ativo se qualquer um dos seus logs estiver", () => {
    const pedido = new Map<string, string[]>([
      ["c1", ["Logs/A.md", "Logs/B.md"]],
      ["c2", ["Logs/C.md"]],
    ]);
    const resultado = [log("Logs/A.md", "finalizado"), log("Logs/B.md", "ativo"), log("Logs/C.md", "parado")];
    const ativos = logsAtivosPorCard(pedido, resultado);
    expect(ativos.get("c1")).toBe(true);
    expect(ativos.get("c2")).toBe(false);
  });
});

describe("efeitos pontuais do card", () => {
  const base = { feitos: 1, comentarios: 2, coluna: "Em Andamento" };

  it("detecta checklist marcado, comentário novo e chegada em outra coluna", () => {
    expect(detectarEfeitosCard(base, { ...base, feitos: 2 })).toEqual({
      checklist: true,
      comentario: false,
      chegou: false,
    });
    expect(detectarEfeitosCard(base, { ...base, comentarios: 3 }).comentario).toBe(true);
    expect(detectarEfeitosCard(base, { ...base, coluna: "Concluído" }).chegou).toBe(true);
  });

  it("não dispara quando algo diminui ou fica igual", () => {
    const sem = detectarEfeitosCard(base, { ...base, feitos: 0, comentarios: 1 });
    expect(temEfeito(sem)).toBe(false);
    expect(temEfeito(detectarEfeitosCard(base, base))).toBe(false);
  });

  it("chavesNovas ignora a primeira leitura e devolve só o que chegou", () => {
    expect(chavesNovas(null, ["a", "b"])).toEqual([]);
    expect(chavesNovas(new Set(["a"]), ["a", "b", "c"])).toEqual(["b", "c"]);
    expect(chavesNovas(new Set(["a", "b"]), ["a"])).toEqual([]);
  });
});
