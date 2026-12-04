import { describe, expect, it } from "vitest";
import { erroDeTamanho } from "./erroTamanho";

describe("erroDeTamanho", () => {
  it("reconhece a mensagem do backend para arquivo grande demais", () => {
    expect(erroDeTamanho("O arquivo tem mais de 50 MB e não pode ser aberto aqui.")).toBe(true);
  });

  it("não reconhece outros erros de carga", () => {
    expect(erroDeTamanho("Arquivo não encontrado.")).toBe(false);
    expect(erroDeTamanho("")).toBe(false);
  });
});
