import { describe, expect, it } from "vitest";
import { linguagemDoArquivo, validarJson, validarJsonl } from "./validacaoTexto";

describe("validacaoTexto", () => {
  it("json válido", () => {
    expect(validarJson('{"a": 1}')).toEqual({ ok: true });
    expect(validarJson("[1, 2, 3]")).toEqual({ ok: true });
  });

  it("json inválido informa linha e coluna", () => {
    const simples = validarJson('{"a": }');
    expect(simples.ok).toBe(false);
    if (!simples.ok) {
      expect(simples.mensagem.length).toBeGreaterThan(0);
      expect(simples.linha).toBe(1);
      expect(simples.coluna).toBe(7);
    }

    const emVariasLinhas = validarJson('{\n  "a": 1,\n  "b": x\n}');
    expect(emVariasLinhas.ok).toBe(false);
    if (!emVariasLinhas.ok) {
      expect(emVariasLinhas.linha).toBe(3);
      expect(emVariasLinhas.coluna).toBe(8);
    }
  });

  it("json vazio é aceito", () => {
    expect(validarJson("")).toEqual({ ok: true });
    expect(validarJson("  \n\t ")).toEqual({ ok: true });
  });

  it("jsonl aceita linhas vazias e acusa a linha ruim", () => {
    const r = validarJsonl('{"a":1}\n\n{x}\n');
    expect(r.mais).toBe(false);
    expect(r.problemas).toHaveLength(1);
    expect(r.problemas[0].linha).toBe(3);
    expect(validarJsonl('{"a":1}\r\n\r\n{"b":2}\r\n')).toEqual({ problemas: [], mais: false });
  });

  it("jsonl limita a 20 problemas", () => {
    const texto = Array.from({ length: 25 }, () => "{x}").join("\n");
    const r = validarJsonl(texto);
    expect(r.problemas).toHaveLength(20);
    expect(r.problemas[19].linha).toBe(20);
    expect(r.mais).toBe(true);

    const exato = validarJsonl(Array.from({ length: 20 }, () => "{x}").join("\n"));
    expect(exato.problemas).toHaveLength(20);
    expect(exato.mais).toBe(false);
  });

  it("linguagem pelo nome do arquivo", () => {
    expect(linguagemDoArquivo("a.JSONL")).toBe("json");
    expect(linguagemDoArquivo("pasta/a.json")).toBe("json");
    expect(linguagemDoArquivo("x.htm")).toBe("html");
    expect(linguagemDoArquivo("x.HTML")).toBe("html");
    expect(linguagemDoArquivo("x.txt")).toBe("texto");
    expect(linguagemDoArquivo("x.csv")).toBe("texto");
    expect(linguagemDoArquivo("semextensao")).toBe("texto");
  });
});
