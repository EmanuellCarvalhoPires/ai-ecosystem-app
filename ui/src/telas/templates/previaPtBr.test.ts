import { describe, expect, it } from "vitest";
import { mensagemPreviaPtBr } from "./previaPtBr";

describe("mensagem da prévia em pt-BR", () => {
  it("traduz o erro de dados com campos obrigatórios e valores inválidos", () => {
    const cru =
      'The data does not match the template "nota".\u0020Fix and try again:\n- Field "titulo" (string) is required: título da nota\n- Field "valor" (number): must be a number, got "abc".\nCall get_template_schema for the fields and an example.';
    const r = mensagemPreviaPtBr(cru);
    expect(r).toContain('O campo "titulo" (texto) é obrigatório (título da nota).');
    expect(r).toContain('O campo "valor" deve ser um número; recebi "abc".');
    expect(r).not.toContain("get_template_schema");
  });

  it("traduz erro de compilação do molde", () => {
    expect(mensagemPreviaPtBr("target_path does not compile: x")).toBe("O caminho de destino do molde tem um erro: x");
  });

  it("mensagem desconhecida em inglês ganha prefixo em português", () => {
    expect(mensagemPreviaPtBr("boom")).toBe("Não foi possível gerar a prévia. Detalhe técnico: boom");
  });

  it("mensagem já em português fica como está", () => {
    expect(mensagemPreviaPtBr("Molde não encontrado.")).toBe("Molde não encontrado.");
  });
});
