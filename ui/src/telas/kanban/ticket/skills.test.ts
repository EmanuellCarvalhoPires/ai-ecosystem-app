import { describe, expect, it } from "vitest";
import type { SkillDescoberta, SkillsFavoritas, SkillTicket } from "../apiKanban";
import { construirListaDeSkills, filtrarSkills, ordenarSkills } from "./skills";

function skill(
  harness: "claude" | "antigravity",
  name: string,
  description: string,
): SkillDescoberta {
  return {
    harness,
    name,
    description,
    origin: "user",
    path: `/skills/${name}/SKILL.md`,
  };
}

describe("skills do ticket", () => {
  it("lista inclui skills ativas ausentes do disco", () => {
    const descobertas: SkillDescoberta[] = [
      skill("claude", "grill-me", "Entrevista sobre o plano"),
      skill("antigravity", "outra-ag", "Skill de outro agente"),
    ];
    const ativas: SkillTicket[] = [
      { harness: "claude", name: "Grill-Me" },
      { harness: "claude", name: "plug:desinstalada" },
      { harness: "antigravity", name: "outra-ag" },
    ];

    const lista = construirListaDeSkills(descobertas, ativas, "claude");
    expect(lista).toHaveLength(2);

    const presente = lista.find((i) => i.name === "grill-me");
    expect(presente).toMatchObject({
      harness: "claude",
      ativa: true,
      ausente: false,
    });

    const ausente = lista.find((i) => i.name === "plug:desinstalada");
    expect(ausente).toEqual({
      harness: "claude",
      name: "plug:desinstalada",
      description: "",
      ativa: true,
      ausente: true,
    });
  });

  it("busca exige todas as palavras e ignora acentos", () => {
    const descobertas: SkillDescoberta[] = [
      skill("claude", "revisão-código", "Aplica verificação automática de estilo"),
      skill("claude", "revisao-rapida", "Só checagem simples"),
      skill("claude", "documentação", "Gera revisão completa em Markdown"),
    ];
    const lista = construirListaDeSkills(
      descobertas,
      [{ harness: "claude", name: "revisão-código" }],
      "claude",
    );

    const todas = filtrarSkills(lista, "revisao verificacao", false);
    expect(todas.map((i) => i.name)).toEqual(["revisão-código"]);

    const cruzada = filtrarSkills(lista, "REVISAO markdown", false);
    expect(cruzada.map((i) => i.name)).toEqual(["documentação"]);

    const soAtivas = filtrarSkills(lista, "", true);
    expect(soAtivas.map((i) => i.name)).toEqual(["revisão-código"]);
  });

  it("favoritas vêm primeiro e nome antes de descrição", () => {
    const descobertas: SkillDescoberta[] = [
      skill("claude", "alpha-desc", "Usa busca semântica para planos"),
      skill("claude", "zeta-plano", "Descrição comum"),
      skill("claude", "beta-fav-desc", "Ajuda no plano de testes"),
      skill("claude", "omega-fav-nome", "Sem relação no nome? Não, tem plano"),
    ];
    // Ajusta os nomes para testar exatamente: favoritas (nome antes de descrição) depois não favoritas (nome antes de descrição)
    descobertas[3] = skill("claude", "plano-favorita", "Outras palavras");

    const lista = construirListaDeSkills(descobertas, [], "claude");
    const favoritas: SkillsFavoritas = {
      claude: ["beta-fav-desc", "plano-favorita"],
      antigravity: [],
    };

    const ordenadas = ordenarSkills(lista, favoritas, "plano");
    expect(ordenadas.map((i) => i.name)).toEqual([
      "plano-favorita",
      "beta-fav-desc",
      "zeta-plano",
      "alpha-desc",
    ]);

    const semBusca = ordenarSkills(lista, favoritas, "");
    expect(semBusca.map((i) => i.name)).toEqual([
      "beta-fav-desc",
      "plano-favorita",
      "alpha-desc",
      "zeta-plano",
    ]);
  });
});
