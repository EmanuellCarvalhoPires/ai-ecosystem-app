import { describe, expect, it } from "vitest";
import { extrairCampoDeErroPrevia, mensagemPreviaPtBr } from "./previaPtBr";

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

  it("remove linhas de stack trace e nunca exibe JSON cru", () => {
    const comStack = "target_path does not compile: sintaxe inválida\n    at render (molde.js:12:4)\n    at main (app.js:3:1)";
    const limpo = mensagemPreviaPtBr(comStack);
    expect(limpo).toBe("O caminho de destino do molde tem um erro: sintaxe inválida");
    expect(limpo).not.toContain("at render");

    const jsonCru = '{"error": "Field \\"titulo\\" (string) is required"}';
    const traduzido = mensagemPreviaPtBr(jsonCru);
    expect(traduzido).toContain('O campo "titulo" (texto) é obrigatório.');
    expect(traduzido).not.toContain("{");
  });

  it("extrai o campo citado em mensagens de erro da prévia", () => {
    expect(extrairCampoDeErroPrevia('Field "data" (date) is required')).toBe("data");
    expect(extrairCampoDeErroPrevia("O campo valor precisa ser um número.")).toBe("valor");
    expect(extrairCampoDeErroPrevia("Erro genérico")).toBeNull();
  });
});
