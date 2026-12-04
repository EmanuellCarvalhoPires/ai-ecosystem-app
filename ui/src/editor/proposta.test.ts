import { EditorState } from "@codemirror/state";
import { unifiedMergeView } from "@codemirror/merge";
import { describe, expect, it } from "vitest";
import { linhasDoTrecho, listarTrechos, previaDoTrecho, resumoDaProposta } from "./proposta";
import { extensaoBlocosProposta, indiceDoTrechoAtivo } from "./propostaBlocos";

describe("resumoDaProposta", () => {
  it("resumo de uma linha trocada", () => {
    const resumo = resumoDaProposta("a\nb\nc\n", "a\nB\nc\n");
    expect(resumo).toEqual({
      trechos: 1,
      linhasAdicionadas: 1,
      linhasRemovidas: 1,
    });
  });

  it("resumo de linhas acrescentadas", () => {
    const resumo = resumoDaProposta("a\nb\n", "a\nb\nc\nd\n");
    expect(resumo).toEqual({
      trechos: 1,
      linhasAdicionadas: 2,
      linhasRemovidas: 0,
    });
  });

  it("resumo de textos iguais é zero", () => {
    const resumo = resumoDaProposta("a\nb\n", "a\nb\n");
    expect(resumo).toEqual({
      trechos: 0,
      linhasAdicionadas: 0,
      linhasRemovidas: 0,
    });
  });
});

describe("linhasDoTrecho", () => {
  it("linhas do trecho ignora a quebra final", () => {
    expect(linhasDoTrecho("a\nb\n")).toBe(2);
    expect(linhasDoTrecho("a\nb")).toBe(2);
    expect(linhasDoTrecho("a")).toBe(1);
  });

  it("linhas do trecho vazio é zero", () => {
    expect(linhasDoTrecho("")).toBe(0);
  });
});

describe("previaDoTrecho", () => {
  it("tira marcadores de título, lista, citação e destaque", () => {
    expect(previaDoTrecho("## Escopo do **projeto**")).toBe("Escopo do projeto");
    expect(previaDoTrecho("- [ ] Revisar `SLAs`")).toBe("Revisar SLAs");
    expect(previaDoTrecho("> citação")).toBe("citação");
    expect(previaDoTrecho("12. item numerado")).toBe("item numerado");
  });

  it("pula linhas em branco e devolve vazio sem texto", () => {
    expect(previaDoTrecho("\n\nprimeira\nsegunda")).toBe("primeira");
    expect(previaDoTrecho("\n  \n")).toBe("");
  });

  it("corta textos longos com reticências", () => {
    const longa = "a".repeat(200);
    const previa = previaDoTrecho(longa);
    expect(previa.length).toBe(90);
    expect(previa.endsWith("…")).toBe(true);
  });
});

describe("listarTrechos", () => {
  function estadoComDiff(base: string, proposto: string): EditorState {
    return EditorState.create({
      doc: proposto,
      extensions: [
        unifiedMergeView({ original: base, gutter: false, mergeControls: false }),
        extensaoBlocosProposta,
      ],
    });
  }

  it("devolve null fora do diff", () => {
    expect(listarTrechos(EditorState.create({ doc: "a" }))).toBeNull();
  });

  it("descreve troca, acréscimo e remoção com linha e prévia", () => {
    const base = "# T\na\nb\nc\nd\ne\nf\ng\n";
    const proposto = "# T\nA\nb\nc\nd\ne\nf\nnovo\ng\n";
    const lido = listarTrechos(estadoComDiff(base, proposto));
    expect(lido).not.toBeNull();
    const { trechos, ativo } = lido!;
    expect(trechos).toHaveLength(2);
    expect(ativo).toBe(0);
    expect(trechos[0]).toMatchObject({
      indice: 0,
      linha: 2,
      tipo: "troca",
      linhasAdicionadas: 1,
      linhasRemovidas: 1,
      previa: "A",
    });
    expect(trechos[1]).toMatchObject({
      indice: 1,
      linha: 8,
      tipo: "adicao",
      linhasAdicionadas: 1,
      linhasRemovidas: 0,
      previa: "novo",
    });
  });

  it("remoção usa a prévia do texto removido", () => {
    const lido = listarTrechos(estadoComDiff("x\ny\nz\n", "x\nz\n"));
    expect(lido?.trechos[0]).toMatchObject({ tipo: "remocao", previa: "y" });
  });
});

describe("indiceDoTrechoAtivo", () => {
  const trecho = (fromB: number, endB: number) =>
    ({ fromB, endB }) as unknown as Parameters<typeof indiceDoTrechoAtivo>[0][number];
  const chunks = [trecho(0, 5), trecho(20, 30), trecho(50, 50)];

  it("sem posição, o primeiro; sem trechos, -1", () => {
    expect(indiceDoTrechoAtivo(chunks, null)).toBe(0);
    expect(indiceDoTrechoAtivo([], 3)).toBe(-1);
  });

  it("posição dentro de um trecho escolhe esse trecho", () => {
    expect(indiceDoTrechoAtivo(chunks, 25)).toBe(1);
    expect(indiceDoTrechoAtivo(chunks, 50)).toBe(2);
  });

  it("trecho resolvido passa o ativo para o próximo, ou o último", () => {
    expect(indiceDoTrechoAtivo(chunks, 10)).toBe(1);
    expect(indiceDoTrechoAtivo(chunks, 99)).toBe(2);
  });
});
