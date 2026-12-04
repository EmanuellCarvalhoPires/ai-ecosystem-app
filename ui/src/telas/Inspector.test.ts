import { describe, expect, it } from "vitest";
import { resumoRespostaErro, tamanhoComTokens } from "./Inspector";

describe("Inspector: tamanho e tokens da chamada", () => {
  it("mostra o tamanho com a estimativa de tokens", () => {
    expect(tamanhoComTokens({ bytes_resposta: 340, tokens_estimados: 85 })).toBe("340 B (~85 tokens)");
    expect(tamanhoComTokens({ bytes_resposta: 40960, tokens_estimados: 10240 })).toBe("40,0 KB (~10.240 tokens)");
  });

  it("o texto copiado leva a estimativa e o erro", () => {
    expect(resumoRespostaErro({ bytes_resposta: 4, tokens_estimados: 1, erro: null })).toBe(
      "4 B (~1 token) — Sem erro",
    );
    expect(resumoRespostaErro({ bytes_resposta: 8, tokens_estimados: 2, erro: "falhou" })).toBe(
      "8 B (~2 tokens) — Erro: falhou",
    );
  });
});
