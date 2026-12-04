import { describe, expect, it } from "vitest";
import type { EstadoFoco, EstadoTimer } from "./apiSticky";
import {
  destinoPorTeclado,
  duracaoDaEdicao,
  duracaoDoFormulario,
  ehDeHoje,
  horaConclusao,
  horarioDoFormulario,
  indiceDestacado,
  indiceDeSoltura,
  limitarIndice,
  moverNaLista,
  resumoAgora,
  rotuloSituacao,
  textoConcluidasHoje,
  textoPendentes,
} from "./focoLogica";

function estado(timer: EstadoTimer | null, pendentes = [{ titulo: "Revisar o PR", duracao_min: 60 as number | null, horario: null as string | null }]): EstadoFoco {
  return { fila: { pendentes, concluidas: [] }, timer, agora_ms: 0 };
}

function timer(extra: Partial<EstadoTimer> = {}): EstadoTimer {
  return {
    titulo: "Revisar o PR",
    duracao_seg: 3600,
    acumulado_seg: 0,
    iniciado_em_ms: null,
    esgotado_avisado: false,
    ...extra,
  };
}

describe("resumo da tarefa atual", () => {
  it("sem tarefa pendente", () => {
    const r = resumoAgora(estado(null, []), 0);
    expect(r.situacao).toBe("sem-tarefa");
    expect(r.tarefa).toBeNull();
    expect(resumoAgora(null, 0).situacao).toBe("sem-tarefa");
  });

  it("tarefa com duração e sem timer iniciado fica parada", () => {
    const r = resumoAgora(estado(null), 0);
    expect(r.situacao).toBe("parado");
    expect(r.restanteSeg).toBe(3600);
    expect(r.percentual).toBe(0);
  });

  it("tarefa sem duração é sem timer", () => {
    expect(resumoAgora(estado(null, [{ titulo: "x", duracao_min: null, horario: null }]), 0).situacao).toBe("sem-timer");
  });

  it("timer de outra tarefa é ignorado", () => {
    expect(resumoAgora(estado(timer({ titulo: "Outra" })), 0).situacao).toBe("parado");
  });

  it("timer rodando calcula o restante e o percentual", () => {
    const r = resumoAgora(estado(timer({ acumulado_seg: 600, iniciado_em_ms: 1_000_000 })), 1_000_000 + 600_000);
    expect(r.situacao).toBe("rodando");
    expect(r.restanteSeg).toBe(2400);
    expect(r.percentual).toBe(33);
  });

  it("timer pausado mantém o restante", () => {
    const r = resumoAgora(estado(timer({ acumulado_seg: 1308 })), 5_000_000);
    expect(r.situacao).toBe("pausado");
    expect(r.restanteSeg).toBe(2292);
  });

  it("tempo esgotado tem restante negativo", () => {
    const r = resumoAgora(estado(timer({ acumulado_seg: 3665 })), 0);
    expect(r.situacao).toBe("esgotado");
    expect(r.restanteSeg).toBe(-65);
    expect(r.percentual).toBe(100);
  });

  it("rótulos das situações", () => {
    expect(rotuloSituacao("rodando")).toBe("Rodando");
    expect(rotuloSituacao("esgotado")).toBe("Tempo esgotado");
    expect(rotuloSituacao("sem-tarefa")).toBe("");
  });
});

describe("duração do formulário", () => {
  it("sem texto manual vale o atalho", () => {
    expect(duracaoDoFormulario(30, "")).toEqual({ ok: true, minutos: 30 });
    expect(duracaoDoFormulario(null, "  ")).toEqual({ ok: true, minutos: null });
  });

  it("o texto manual vence o atalho", () => {
    expect(duracaoDoFormulario(30, "1h30")).toEqual({ ok: true, minutos: 90 });
    expect(duracaoDoFormulario(null, "50 min")).toEqual({ ok: true, minutos: 50 });
  });

  it("texto inválido devolve o motivo", () => {
    const r = duracaoDoFormulario(30, "abc");
    expect(r.ok).toBe(false);
  });

  it("na edição, campo vazio é sem timer", () => {
    expect(duracaoDaEdicao("")).toEqual({ ok: true, minutos: null });
    expect(duracaoDaEdicao("45 min")).toEqual({ ok: true, minutos: 45 });
    expect(duracaoDaEdicao("0").ok).toBe(false);
  });
});

describe("reordenação", () => {
  it("move um item para outra posição", () => {
    expect(moverNaLista(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(moverNaLista(["a", "b", "c", "d"], 3, 0)).toEqual(["d", "a", "b", "c"]);
  });

  it("limita o destino e ignora origem inválida", () => {
    expect(moverNaLista(["a", "b"], 0, 9)).toEqual(["b", "a"]);
    expect(moverNaLista(["a", "b"], 5, 0)).toEqual(["a", "b"]);
    expect(limitarIndice(-3, 4)).toBe(0);
    expect(limitarIndice(9, 4)).toBe(3);
    expect(limitarIndice(2, 0)).toBe(0);
  });

  it("Alt+seta respeita as pontas", () => {
    expect(destinoPorTeclado(0, 4, "ArrowUp")).toBeNull();
    expect(destinoPorTeclado(1, 4, "ArrowUp")).toBe(0);
    expect(destinoPorTeclado(3, 4, "ArrowDown")).toBeNull();
    expect(destinoPorTeclado(1, 4, "ArrowDown")).toBe(2);
    expect(destinoPorTeclado(1, 4, "Enter")).toBeNull();
  });

  it("acha a linha de soltura pelo ponteiro", () => {
    const centros = [20, 70, 120, 170];
    expect(indiceDeSoltura(centros, 5)).toBe(0);
    expect(indiceDeSoltura(centros, 75)).toBe(1);
    expect(indiceDeSoltura(centros, 400)).toBe(3);
    expect(indiceDeSoltura([], 10)).toBe(0);
  });
});

describe("textos e datas", () => {
  it("contagens no singular e no plural", () => {
    expect(textoPendentes(0)).toBe("0 pendentes");
    expect(textoPendentes(1)).toBe("1 pendente");
    expect(textoPendentes(4)).toBe("4 pendentes");
    expect(textoConcluidasHoje(0)).toBe("nenhuma concluída hoje");
    expect(textoConcluidasHoje(1)).toBe("1 concluída hoje");
    expect(textoConcluidasHoje(2)).toBe("2 concluídas hoje");
  });

  it("hora da conclusão e dia de hoje", () => {
    const iso = new Date(2026, 10, 26, 9, 41).toISOString();
    expect(horaConclusao(iso)).toBe("09:41");
    expect(horaConclusao("lixo")).toBe("");
    const agora = new Date(2026, 10, 26, 18, 0).getTime();
    expect(ehDeHoje(iso, agora)).toBe(true);
    expect(ehDeHoje(new Date(2026, 10, 25, 23, 0).toISOString(), agora)).toBe(false);
    expect(ehDeHoje("lixo", agora)).toBe(false);
  });
});

describe("horário do formulário", () => {
  it("vazio é sem horário e texto livre vira HH:MM", () => {
    expect(horarioDoFormulario("")).toEqual({ ok: true, horario: null });
    expect(horarioDoFormulario("15h30")).toEqual({ ok: true, horario: "15:30" });
    expect(horarioDoFormulario("9:05")).toEqual({ ok: true, horario: "09:05" });
  });

  it("inválido devolve o motivo", () => {
    const r = horarioDoFormulario("amanhã");
    expect(r.ok).toBe(false);
  });
});

describe("tarefa destacada quando o horário chega", () => {
  const pendentes = [{ titulo: "A" }, { titulo: "B" }, { titulo: "C" }];

  it("sem aviso, nada é destacado", () => {
    expect(indiceDestacado(pendentes, null)).toBeNull();
  });

  it("usa o índice do aviso quando o título bate", () => {
    expect(indiceDestacado(pendentes, { titulo: "B", indice: 1 })).toBe(1);
  });

  it("se a fila mudou, procura pelo título", () => {
    expect(indiceDestacado(pendentes, { titulo: "C", indice: 0 })).toBe(2);
  });

  it("tarefa que saiu da fila não destaca nada", () => {
    expect(indiceDestacado(pendentes, { titulo: "Z", indice: 1 })).toBeNull();
  });
});
