import { describe, expect, it } from "vitest";
import {
  chaveDeCache,
  ehInformacaoDeConsulta,
  formatarData,
  formatarDataHora,
  pecasDoValor,
  textoDoErro,
} from "./valoresConsulta";

describe("valoresConsulta", () => {
  it("formata data", () => {
    expect(formatarData("2026-11-14")).toBe("14/11/2026");
    expect(formatarData("ontem")).toBe("ontem");
    expect(pecasDoValor({ tipo: "data", valor: "2026-11-14" })).toEqual([
      { tipo: "texto", texto: "14/11/2026" },
    ]);
  });

  it("formata data e hora no fuso escrito", () => {
    expect(formatarDataHora("2026-11-14T23:30:00-03:00")).toBe("14/11/2026 23:30");
    expect(formatarDataHora("2026-11-14T02:05:00+09:00")).toBe("14/11/2026 02:05");
    expect(formatarDataHora("lixo")).toBe("lixo");
  });

  it("link vira peça com o caminho como alvo", () => {
    expect(
      pecasDoValor({ tipo: "link", valor: { caminho: "Pasta/Nota.md", alvo: "Nota", exibicao: "Minha nota" } }),
    ).toEqual([{ tipo: "link", texto: "Minha nota", alvo: "Pasta/Nota.md" }]);
    expect(
      pecasDoValor({ tipo: "link", valor: { caminho: null, alvo: "Solta", exibicao: "Solta" } }),
    ).toEqual([{ tipo: "link", texto: "Solta", alvo: "Solta" }]);
  });

  it("lista vira peça lista", () => {
    expect(
      pecasDoValor({
        tipo: "lista",
        valor: [
          { tipo: "texto", valor: "a" },
          { tipo: "booleano", valor: true },
        ],
      }),
    ).toEqual([
      {
        tipo: "lista",
        itens: [[{ tipo: "texto", texto: "a" }], [{ tipo: "texto", texto: "Sim" }]],
      },
    ]);
  });

  it("nulo não gera peça", () => {
    expect(pecasDoValor({ tipo: "nulo" })).toEqual([]);
  });

  it("booleano vira Sim ou Não", () => {
    expect(pecasDoValor({ tipo: "booleano", valor: true })).toEqual([{ tipo: "texto", texto: "Sim" }]);
    expect(pecasDoValor({ tipo: "booleano", valor: false })).toEqual([{ tipo: "texto", texto: "Não" }]);
  });

  it("reconhece a informação dataview", () => {
    expect(ehInformacaoDeConsulta("dataview")).toBe(true);
    expect(ehInformacaoDeConsulta("  DataView ")).toBe(true);
    expect(ehInformacaoDeConsulta("dataviewjs")).toBe(false);
    expect(ehInformacaoDeConsulta(null)).toBe(false);
  });

  it("texto do erro com e sem posição", () => {
    expect(textoDoErro({ mensagem: "falhou", posicao: { linha: 2, coluna: 5 } })).toBe(
      "Erro na consulta (linha 2, coluna 5): falhou",
    );
    expect(textoDoErro({ mensagem: "falhou", posicao: null })).toBe("Erro na consulta: falhou");
  });

  it("chave de cache muda com a versão", () => {
    const a = chaveDeCache("nota.md", "LIST", 0);
    expect(chaveDeCache("nota.md", "LIST", 0)).toBe(a);
    expect(chaveDeCache("nota.md", "LIST", 1)).not.toBe(a);
    expect(chaveDeCache("outra.md", "LIST", 0)).not.toBe(a);
    expect(chaveDeCache("nota.md", "TABLE", 0)).not.toBe(a);
  });
});
