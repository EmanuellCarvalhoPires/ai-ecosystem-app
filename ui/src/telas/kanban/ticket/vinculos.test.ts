import { describe, expect, it } from "vitest";
import type { VinculoTicket } from "../apiKanban";
import {
  agenteDasTags,
  agruparPorDia,
  agruparVinculosPorTipo,
  ehImagem,
  limparTituloDeLog,
  nomeDeImagemColada,
  tipoInverso,
} from "./vinculos";

describe("vinculos", () => {
  it("agrupa vínculos na ordem do plugin", () => {
    const entrada: VinculoTicket[] = [
      { type: "duplicated_by", target: "T-5" },
      { type: "blocked_by", target: "T-3" },
      { type: "relates", target: "T-1" },
      { type: "blocks", target: "T-2" },
      { type: "relates", target: "T-1b" },
      { type: "duplicates", target: "T-4" },
    ];

    const grupos = agruparVinculosPorTipo(entrada);
    expect(grupos.map((g) => g.tipo)).toEqual([
      "relates",
      "blocks",
      "blocked_by",
      "duplicates",
      "duplicated_by",
    ]);
    expect(grupos[0].vinculos.map((v) => v.target)).toEqual(["T-1", "T-1b"]);
    expect(agruparVinculosPorTipo([{ type: "blocks", target: "T-9" }]).map((g) => g.tipo)).toEqual([
      "blocks",
    ]);
    expect(agruparVinculosPorTipo([])).toEqual([]);

    expect(tipoInverso("relates")).toBe("relates");
    expect(tipoInverso("blocks")).toBe("blocked_by");
    expect(tipoInverso("blocked_by")).toBe("blocks");
    expect(tipoInverso("duplicates")).toBe("duplicated_by");
    expect(tipoInverso("duplicated_by")).toBe("duplicates");
  });

  it("reconhece extensões de imagem", () => {
    for (const ext of ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"]) {
      expect(ehImagem(`foto.${ext}`)).toBe(true);
      expect(ehImagem(`pasta/FOTO.${ext.toUpperCase()}`)).toBe(true);
    }
    expect(ehImagem("documento.pdf")).toBe(false);
    expect(ehImagem("nota.md")).toBe(false);
    expect(ehImagem("sem-extensao")).toBe(false);
  });

  it("nome de imagem colada", () => {
    const data = new Date(2026, 10, 18, 9, 5, 7);
    expect(nomeDeImagemColada(data, "png")).toBe("image-20261118090507.png");
    expect(nomeDeImagemColada(data, "image/jpeg")).toBe("image-20261118090507.jpg");
    expect(nomeDeImagemColada(data, ".WEBP")).toBe("image-20261118090507.webp");
  });

  it("título de log sem a data", () => {
    expect(limparTituloDeLog("07-11-2026 - 14h32 - Sessão de trabalho")).toBe(
      "Sessão de trabalho",
    );
    expect(limparTituloDeLog("Sessão de trabalho - 07-11-2026 - 14h32")).toBe(
      "Sessão de trabalho",
    );
    expect(limparTituloDeLog("Sessão sem data")).toBe("Sessão sem data");

    const dia1A = new Date(2026, 10, 18, 15, 0).getTime();
    const dia1B = new Date(2026, 10, 18, 9, 30).getTime();
    const dia2 = new Date(2026, 10, 17, 20, 0).getTime();
    const agrupado = agruparPorDia(
      [
        { id: "a", ts: dia1A },
        { id: "b", ts: dia1B },
        { id: "c", ts: dia2 },
      ],
      (x) => x.ts,
    );
    expect(agrupado).toHaveLength(2);
    expect(agrupado[0].chave).toBe("2026-11-18");
    expect(agrupado[0].itens.map((i) => i.id)).toEqual(["a", "b"]);
    expect(agrupado[1].chave).toBe("2026-11-17");
    expect(agrupado[1].itens.map((i) => i.id)).toEqual(["c"]);
  });

  it("identifica o agente do log pelas tags", () => {
    expect(agenteDasTags(["log", "#Claude", "sessao/ativo"])).toBe("claude");
    expect(agenteDasTags(["log", "gemini"])).toBe("gemini");
    expect(agenteDasTags(["log", "antigravity", "gemini"])).toBe("antigravity");
    expect(agenteDasTags(["log", "#antigravity/sessao"])).toBe("antigravity");
    expect(agenteDasTags(["log", "desconhecido"])).toBe("outro");
  });
});
