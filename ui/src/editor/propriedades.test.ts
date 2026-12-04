import { describe, expect, it } from "vitest";
import type { EditorView } from "@codemirror/view";
import type { EdicaoPropriedade } from "./apiNotas";
import {
  aplicarEdicaoNoEditor,
  blocoFrontmatter,
  calcularAlteracaoMinima,
  converterValor,
  ehChaveValida,
  valorPadrao,
  type Alteracao,
} from "./propriedades";

const HOJE = "2026-11-16";
const EDICAO: EdicaoPropriedade = { acao: "remover", chave: "a" };

function editorFalso(texto: string) {
  const despachos: Array<{ changes: Alteracao; userEvent: string }> = [];
  const visao = {
    state: { doc: { toString: () => texto } },
    dispatch: (e: { changes: Alteracao; userEvent: string }) => {
      despachos.push(e);
    },
  } as unknown as EditorView;
  return { visao, despachos };
}

describe("propriedades", () => {
  it("alteração mínima troca só o trecho diferente", () => {
    expect(calcularAlteracaoMinima("abcdef", "abXdef")).toEqual({
      from: 2,
      to: 3,
      insert: "X",
    });
  });

  it("alteração mínima de textos iguais devolve null", () => {
    expect(calcularAlteracaoMinima("abc", "abc")).toBeNull();
  });

  it("alteração mínima de inserção no fim", () => {
    expect(calcularAlteracaoMinima("abc", "abcde")).toEqual({
      from: 3,
      to: 3,
      insert: "de",
    });
  });

  it("alteração mínima não parte um par substituto", () => {
    // U+1F600 e U+1F601 compartilham o substituto alto.
    const a = calcularAlteracaoMinima("x\u{1F600}y", "x\u{1F601}y");
    expect(a).toEqual({ from: 1, to: 3, insert: "\u{1F601}" });
    // Sufixo: substitutos altos diferentes, baixo igual.
    const b = calcularAlteracaoMinima("x\u{1F600}", "x\u{1F680}");
    expect(b).toEqual({ from: 1, to: 3, insert: "\u{1F680}" });
  });

  it("bloco do frontmatter vem do começo do texto", () => {
    const texto = "---\na: 1\n---\ncorpo";
    expect(blocoFrontmatter(texto)).toEqual({
      bloco: "---\na: 1\n---\n",
      fim: 13,
    });
  });

  it("texto sem frontmatter tem bloco vazio", () => {
    expect(blocoFrontmatter("corpo")).toEqual({ bloco: "", fim: 0 });
  });

  it("aplicar edição altera só o trecho do bloco", async () => {
    const { visao, despachos } = editorFalso("---\na: 1\n---\ncorpo");
    const r = await aplicarEdicaoNoEditor(visao, EDICAO, {
      aplicar: async () => "---\na: 2\n---\n",
    });
    expect(r).toBe("aplicado");
    expect(despachos).toEqual([
      { changes: { from: 7, to: 8, insert: "2" }, userEvent: "input.propriedade" },
    ]);
  });

  it("aplicar edição devolve inalterado quando o bloco não muda", async () => {
    const { visao, despachos } = editorFalso("---\na: 1\n---\ncorpo");
    const r = await aplicarEdicaoNoEditor(visao, EDICAO, {
      aplicar: async (t) => t,
    });
    expect(r).toBe("inalterado");
    expect(despachos).toHaveLength(0);
  });

  it("aplicar edição desiste se o documento mudou durante a chamada", async () => {
    let texto = "---\na: 1\n---\ncorpo";
    const despachos: unknown[] = [];
    const visao = {
      state: { doc: { toString: () => texto } },
      dispatch: (e: unknown) => despachos.push(e),
    } as unknown as EditorView;
    const r = await aplicarEdicaoNoEditor(visao, EDICAO, {
      aplicar: async () => {
        texto = "outro";
        return "---\na: 2\n---\n";
      },
    });
    expect(r).toBe("documento-mudou");
    expect(despachos).toHaveLength(0);
  });

  it("converter valor entre tipos", () => {
    const c = converterValor;
    expect(c({ tipo: "texto", valor: "a, b,, c" }, "lista", HOJE)).toEqual({
      tipo: "lista",
      valor: ["a", "b", "c"],
    });
    expect(c({ tipo: "lista", valor: ["a", "b"] }, "texto", HOJE)).toEqual({
      tipo: "texto",
      valor: "a, b",
    });
    expect(c({ tipo: "texto", valor: "3,5" }, "numero", HOJE)).toEqual({
      tipo: "numero",
      valor: 3.5,
    });
    expect(c({ tipo: "texto", valor: "abc" }, "numero", HOJE)).toEqual({
      tipo: "numero",
      valor: 0,
    });
    expect(c({ tipo: "numero", valor: 7 }, "texto", HOJE)).toEqual({
      tipo: "texto",
      valor: "7",
    });
    expect(c({ tipo: "booleano", valor: true }, "texto", HOJE)).toEqual({
      tipo: "texto",
      valor: "true",
    });
    expect(c({ tipo: "texto", valor: "Sim" }, "booleano", HOJE)).toEqual({
      tipo: "booleano",
      valor: true,
    });
    expect(c({ tipo: "texto", valor: "não" }, "booleano", HOJE)).toEqual({
      tipo: "booleano",
      valor: false,
    });
    expect(c({ tipo: "data", valor: "2026-01-02" }, "data_hora", HOJE)).toEqual({
      tipo: "data_hora",
      valor: "2026-01-02T00:00",
    });
    expect(
      c({ tipo: "data_hora", valor: "2026-01-02T10:30" }, "data", HOJE),
    ).toEqual({ tipo: "data", valor: "2026-01-02" });
    expect(c({ tipo: "texto", valor: "2026-03-04" }, "data_hora", HOJE)).toEqual({
      tipo: "data_hora",
      valor: "2026-03-04T00:00",
    });
    expect(c({ tipo: "texto", valor: "x" }, "data", HOJE)).toEqual({
      tipo: "data",
      valor: HOJE,
    });
    expect(c({ tipo: "nulo" }, "lista", HOJE)).toEqual({ tipo: "lista", valor: [] });
    expect(c({ tipo: "complexo", valor: { a: 1 } }, "numero", HOJE)).toEqual({
      tipo: "numero",
      valor: 0,
    });
    const igual = { tipo: "texto", valor: "q" } as const;
    expect(c(igual, "texto", HOJE)).toBe(igual);
  });

  it("chave válida e inválida", () => {
    expect(ehChaveValida("titulo")).toBe(true);
    expect(ehChaveValida("data de criação")).toBe(true);
    expect(ehChaveValida("")).toBe(false);
    expect(ehChaveValida("a".repeat(101))).toBe(false);
    expect(ehChaveValida("a:b")).toBe(false);
    expect(ehChaveValida("a#b")).toBe(false);
    expect(ehChaveValida("a\nb")).toBe(false);
    expect(ehChaveValida(" a")).toBe(false);
    expect(ehChaveValida("a ")).toBe(false);
    for (const c of "-?[{&*!|>%@`\"'") {
      expect(ehChaveValida(`${c}x`)).toBe(false);
    }
  });

  it("valor padrão de cada tipo", () => {
    expect(valorPadrao("texto", HOJE)).toEqual({ tipo: "texto", valor: "" });
    expect(valorPadrao("lista", HOJE)).toEqual({ tipo: "lista", valor: [] });
    expect(valorPadrao("numero", HOJE)).toEqual({ tipo: "numero", valor: 0 });
    expect(valorPadrao("booleano", HOJE)).toEqual({
      tipo: "booleano",
      valor: false,
    });
    expect(valorPadrao("data", HOJE)).toEqual({ tipo: "data", valor: HOJE });
    expect(valorPadrao("data_hora", HOJE)).toEqual({
      tipo: "data_hora",
      valor: `${HOJE}T00:00`,
    });
  });
});
