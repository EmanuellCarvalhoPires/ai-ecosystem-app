import { describe, expect, it } from "vitest";
import type { ContaCli, EntradaMutacao, StatusSkill } from "../../api";
import {
  contarSkills,
  estadoSkill,
  FILTRO_INICIAL,
  FILTRO_SKILLS_INICIAL,
  filtrarSkills,
  moverConta,
  novaConta,
  provenienciaSkill,
  faixaDoUso,
  filtrarMutacoes,
  idsDesfeitos,
  montarJornada,
  origensDistintas,
  usoAoVivo,
} from "./logicaAprendizado";

function mutacao(parcial: Partial<EntradaMutacao>): EntradaMutacao {
  return {
    id: "m1",
    momento: "2026-12-20T10:00:00Z",
    origem: "usuario",
    tipo_alvo: "memoria",
    alvo: "Knowledge/Memoria/USER.md",
    acao: "add",
    resumo: "USER.md: +1 entrada",
    hash_antes: null,
    hash_depois: "abc",
    ...parcial,
  };
}

describe("usoAoVivo", () => {
  it("soma a entrada nova com o separador quando já há entradas", () => {
    const uso = usoAoVivo(100, 1000, 2, null, "abcde");
    expect(uso.caracteres).toBe(108);
    expect(uso.percentual).toBe(10);
    expect(uso.faixa).toBe("normal");
  });

  it("não cobra separador na primeira entrada e ignora rascunho vazio", () => {
    expect(usoAoVivo(0, 1000, 0, null, "abc").caracteres).toBe(3);
    expect(usoAoVivo(50, 1000, 1, null, "   ").caracteres).toBe(50);
  });

  it("na edição usa a diferença entre o rascunho e o original", () => {
    expect(usoAoVivo(100, 1000, 3, "abcdef", "abc").caracteres).toBe(97);
    expect(usoAoVivo(100, 110, 3, "abc", "abc".repeat(6)).faixa).toBe("estouro");
  });

  it("marca alerta a partir de 80% e estouro acima do orçamento", () => {
    expect(faixaDoUso(79, 100)).toBe("normal");
    expect(faixaDoUso(80, 100)).toBe("alerta");
    expect(faixaDoUso(101, 100)).toBe("estouro");
  });
});

describe("Registro de mutações", () => {
  const lista: EntradaMutacao[] = [
    mutacao({ id: "a", origem: "usuario", resumo: "USER.md: +1 entrada" }),
    mutacao({ id: "b", origem: "revisor", tipo_alvo: "skill", alvo: "Knowledge/Skills Aprendidas/deploy/SKILL.md", acao: "create", resumo: "Skill deploy criada", rodada: "r1" }),
    mutacao({ id: "c", origem: "usuario", acao: "rollback", resumo: "Desfeito: a", desfaz: "a", momento: "2026-12-21T09:00:00Z" }),
  ];

  it("acha as entradas já desfeitas e as origens distintas", () => {
    expect(idsDesfeitos(lista)).toEqual(new Set(["a"]));
    expect(origensDistintas(lista)).toEqual(["revisor", "usuario"]);
  });

  it("filtra por tipo, origem, texto e oculta os desfazer", () => {
    expect(filtrarMutacoes(lista, { ...FILTRO_INICIAL, tipo: "skill" }).map((e) => e.id)).toEqual(["b"]);
    expect(filtrarMutacoes(lista, { ...FILTRO_INICIAL, origem: "usuario" }).map((e) => e.id)).toEqual(["a", "c"]);
    expect(filtrarMutacoes(lista, { ...FILTRO_INICIAL, texto: "DEPLOY" }).map((e) => e.id)).toEqual(["b"]);
    expect(filtrarMutacoes(lista, { ...FILTRO_INICIAL, ocultarDesfazer: true }).map((e) => e.id)).toEqual(["a", "b"]);
  });

  it("monta a jornada sem os desfazer, com as desfeitas marcadas e o nome da skill", () => {
    const jornada = montarJornada(lista);
    const marcos = jornada.flatMap((d) => d.marcos);
    expect(marcos.map((m) => m.id)).toEqual(["a", "b"]);
    expect(marcos.find((m) => m.id === "a")?.desfeito).toBe(true);
    expect(marcos.find((m) => m.id === "b")?.titulo).toBe("Skill deploy: create");
  });
});

function skill(parcial: Partial<StatusSkill> & { state?: string; provenance?: string }): StatusSkill {
  const { state, provenance, ...resto } = parcial;
  return {
    name: "s",
    scope: "global",
    description: null,
    path: "/x",
    files: 1,
    telemetry: {
      use_count: 0,
      view_count: 0,
      patch_count: 0,
      last_activity_at: null,
      created_by: null,
      created_at: null,
      state: state ?? "ativa",
      pinned: false,
      locked: false,
      provenance: provenance ?? "agent",
    },
    mirrors: [],
    warnings: [],
    ...resto,
  };
}

describe("Skills & Curador (AIE-252)", () => {
  const lista = [
    skill({ name: "b-agente" }),
    skill({ name: "a-velha", state: "stale" }),
    skill({ name: "c-learn", provenance: "learn" }),
    skill({ name: "d-arquivada", archived: true, state: "arquivada", folder: "d-arquivada" }),
    skill({ name: "e-manual", manual: true, provenance: "manual", origin_agent: "claude" }),
    skill({ name: "f-repo", scope: "repo", repo: "C:/repos/app" }),
  ];

  it("normaliza estado e proveniência (aceita os valores antigos)", () => {
    expect(estadoSkill(lista[1])).toBe("obsoleta");
    expect(estadoSkill(lista[3])).toBe("arquivada");
    expect(provenienciaSkill(lista[2])).toBe("learn");
    expect(provenienciaSkill(lista[4])).toBe("manual");
    expect(contarSkills(lista)).toEqual({ ativas: 3, obsoletas: 1, arquivadas: 1, manuais: 1 });
  });

  it("filtra por escopo, proveniência, estado e texto, com ativas primeiro", () => {
    expect(filtrarSkills(lista, FILTRO_SKILLS_INICIAL).map((s) => s.name)).toEqual([
      "b-agente",
      "c-learn",
      "f-repo",
      "a-velha",
      "e-manual",
      "d-arquivada",
    ]);
    expect(filtrarSkills(lista, { ...FILTRO_SKILLS_INICIAL, escopo: "repo" }).map((s) => s.name)).toEqual(["f-repo"]);
    expect(filtrarSkills(lista, { ...FILTRO_SKILLS_INICIAL, proveniencia: "manual" }).map((s) => s.name)).toEqual(["e-manual"]);
    expect(filtrarSkills(lista, { ...FILTRO_SKILLS_INICIAL, estado: "obsoleta" }).map((s) => s.name)).toEqual(["a-velha"]);
    expect(filtrarSkills(lista, { ...FILTRO_SKILLS_INICIAL, texto: "ARQUIV" }).map((s) => s.name)).toEqual(["d-arquivada"]);
  });

  it("o filtro Skills do Registro inclui pacote e telemetria", () => {
    const l = [
      mutacao({ id: "1", tipo_alvo: "skill_pacote", alvo: "C:/Cofre/Knowledge/Skills Aprendidas/deploy" }),
      mutacao({ id: "2", tipo_alvo: "skill_telemetria", alvo: "C:/Cofre/Knowledge/Skills Aprendidas/deploy/.usage.json" }),
      mutacao({ id: "3" }),
    ];
    expect(filtrarMutacoes(l, { ...FILTRO_INICIAL, tipo: "skill" }).map((e) => e.id)).toEqual(["1", "2"]);
    const marcos = montarJornada(l).flatMap((d) => d.marcos);
    expect(marcos.filter((m) => m.tipo === "skill").map((m) => m.titulo)).toEqual(["Skill deploy: add", "Skill deploy: add"]);
  });
});

describe("Worker & Contas (AIE-252)", () => {
  const contas: ContaCli[] = [
    { id: "claude-ativa", cli: "claude", rotulo: "A", ativa: true },
    { id: "claude-2", cli: "claude", rotulo: "B", ativa: true },
    { id: "antigravity-ativa", cli: "antigravity", rotulo: "C", ativa: true },
  ];

  it("reordena a fila sem sair dos limites", () => {
    expect(moverConta(contas, 1, -1).map((c) => c.id)).toEqual(["claude-2", "claude-ativa", "antigravity-ativa"]);
    expect(moverConta(contas, 1, 1).map((c) => c.id)).toEqual(["claude-ativa", "antigravity-ativa", "claude-2"]);
    expect(moverConta(contas, 0, -1).map((c) => c.id)).toEqual(contas.map((c) => c.id));
  });

  it("cria conta nova com id único e sem token", () => {
    const nova = novaConta("claude", contas);
    expect(nova.id).toBe("claude-3");
    expect(nova.apelido).toBeNull();
    expect(nova.ativa).toBe(true);
  });
});
