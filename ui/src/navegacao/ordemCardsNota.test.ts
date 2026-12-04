import { describe, expect, it } from "vitest";
import { ORDEM_CARDS_NOTA } from "./ordemCardsNota";
import fonte from "./PainelDireito.tsx?raw";

describe("ordem dos cards do painel lateral da nota", () => {
  it("Sumário vem antes de Agrupamento, depois Menções e Links de saída", () => {
    expect([...ORDEM_CARDS_NOTA]).toEqual(["sumario", "agrupamento", "mencoes", "links-saida"]);
  });

  it("o painel renderiza todos os ids da ordem, e só eles", () => {
    const inicio = fonte.indexOf("const cards: Record<IdCardNota");
    const bloco = fonte.slice(inicio, fonte.indexOf("return (", inicio));
    for (const id of ORDEM_CARDS_NOTA) expect(bloco).toMatch(new RegExp(String.raw`(^|\s)"?${id}"?: \(`));
    expect(fonte).toContain("ORDEM_CARDS_NOTA.map");
  });
});
