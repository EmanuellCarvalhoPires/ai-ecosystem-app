import { describe, expect, it } from "vitest";
import type { ResultadoBusca } from "./apiNavegacao";
import { agruparResultados, destacar } from "./busca";

/** Resultado de busca com os campos que não importam preenchidos. */
function resultado(caminho: string, linha: number | null = 1): ResultadoBusca {
  const nome = caminho.slice(caminho.lastIndexOf("/") + 1).replace(/\.md$/, "");
  return { caminho, nome, linha, trecho: `linha ${linha}`, secao_titulo: null };
}

describe("busca", () => {
  it("agrupa resultados por nota na ordem", () => {
    const grupos = agruparResultados([
      resultado("b.md", 1),
      resultado("a.md", 2),
      resultado("b.md", 5),
      resultado("c.md", 3),
      resultado("a.md", 9),
    ]);
    expect(grupos.map((g) => g.caminho)).toEqual(["b.md", "a.md", "c.md"]);
    expect(grupos[0]?.trechos.map((t) => t.linha)).toEqual([1, 5]);
    expect(grupos[1]?.trechos.map((t) => t.linha)).toEqual([2, 9]);
    expect(grupos[2]?.trechos).toHaveLength(1);
  });

  it("pasta do grupo", () => {
    const grupos = agruparResultados([
      resultado("Projetos/Ativos/plano.md"),
      resultado("raiz.md"),
      resultado("Diario/hoje.md"),
    ]);
    expect(grupos.map((g) => g.pasta)).toEqual(["Projetos/Ativos", "", "Diario"]);
    expect(grupos.map((g) => g.nome)).toEqual(["plano", "raiz", "hoje"]);
  });

  it("destaca sem acentos e sem maiúsculas", () => {
    expect(destacar("Reunião de AÇÃO amanhã", "acao")).toEqual([
      { texto: "Reunião de ", destacado: false },
      { texto: "AÇÃO", destacado: true },
      { texto: " amanhã", destacado: false },
    ]);
    expect(destacar("Reunião", "REUNIAO")).toEqual([{ texto: "Reunião", destacado: true }]);
    // O texto original (com acentos) é preservado, mesmo em forma decomposta.
    const decomposto = "ação";
    expect(destacar(decomposto, "acao")).toEqual([{ texto: decomposto, destacado: true }]);
  });

  it("destaca várias palavras", () => {
    expect(destacar("Plano de trabalho do plano", "plano  trabalho")).toEqual([
      { texto: "Plano", destacado: true },
      { texto: " de ", destacado: false },
      { texto: "trabalho", destacado: true },
      { texto: " do ", destacado: false },
      { texto: "plano", destacado: true },
    ]);
    // Trechos sobrepostos se juntam.
    expect(destacar("abcdef", "abc cde")).toEqual([
      { texto: "abcde", destacado: true },
      { texto: "f", destacado: false },
    ]);
  });

  it("sem consulta não destaca", () => {
    expect(destacar("um texto qualquer", "")).toEqual([{ texto: "um texto qualquer", destacado: false }]);
    expect(destacar("um texto qualquer", "   ")).toEqual([{ texto: "um texto qualquer", destacado: false }]);
    expect(destacar("um texto qualquer", "zzz")).toEqual([{ texto: "um texto qualquer", destacado: false }]);
  });
});
