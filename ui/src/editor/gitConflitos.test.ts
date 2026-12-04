import { describe, expect, it } from "vitest";
import {
  detectarBlocosConflitoTexto,
  textoResolvidoDoBloco,
} from "./gitConflitos";

describe("gitConflitos", () => {
  it("detecta bloco padrão e aplica Manter os dois com MEU primeiro e RECEBIDO depois (decisão v2)", () => {
    const doc = [
      "Linha antes",
      "<<<<<<< HEAD",
      "Meu texto linha 1",
      "Meu texto linha 2",
      "=======",
      "Texto recebido",
      ">>>>>>> origin/main",
      "Linha depois",
    ].join("\n");

    const blocos = detectarBlocosConflitoTexto(doc);
    expect(blocos).toHaveLength(1);
    const b = blocos[0];
    expect(b.linhaInicio).toBe(2);
    expect(b.linhaBase).toBeNull();
    expect(b.linhaSeparador).toBe(5);
    expect(b.linhaFim).toBe(7);

    expect(textoResolvidoDoBloco(b, "meu")).toBe("Meu texto linha 1\nMeu texto linha 2");
    expect(textoResolvidoDoBloco(b, "recebido")).toBe("Texto recebido");
    expect(textoResolvidoDoBloco(b, "ambos")).toBe(
      "Meu texto linha 1\nMeu texto linha 2\nTexto recebido",
    );
  });

  it("detecta bloco diff3 com marcador ||||||| e suporta Usar a base", () => {
    const doc = [
      "<<<<<<< HEAD",
      "Versao minha",
      "||||||| base",
      "Versao original comum",
      "=======",
      "Versao remota",
      ">>>>>>> feature",
    ].join("\n");

    const blocos = detectarBlocosConflitoTexto(doc);
    expect(blocos).toHaveLength(1);
    expect(blocos[0].linhaBase).toBe(3);
    expect(blocos[0].textoBase).toBe("Versao original comum");
    expect(textoResolvidoDoBloco(blocos[0], "base")).toBe("Versao original comum");
  });

  it("detecta múltiplos blocos de conflito no mesmo arquivo", () => {
    const doc = [
      "<<<<<<< HEAD",
      "A1",
      "=======",
      "B1",
      ">>>>>>> main",
      "meio",
      "<<<<<<< HEAD",
      "A2",
      "=======",
      "B2",
      ">>>>>>> main",
    ].join("\n");

    const blocos = detectarBlocosConflitoTexto(doc);
    expect(blocos).toHaveLength(2);
    expect(blocos[0].indice).toBe(0);
    expect(blocos[1].indice).toBe(1);
  });
});
