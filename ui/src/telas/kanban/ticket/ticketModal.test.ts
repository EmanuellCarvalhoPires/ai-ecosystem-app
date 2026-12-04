import { describe, expect, it } from "vitest";
import { CORES_AVATAR } from "../paletas";
import {
  converterWikilinksParaMarkdown,
  corDoAvatar,
  filtrarEOrdenarAtividade,
  formatarDataCurta,
  iniciaisDoNome,
  situacaoDaData,
  tempoRelativo,
} from "./ticketModal";

describe("ticketModal", () => {
  it("situação da data: atrasado, hoje, amanhã e concluído", () => {
    const hoje = new Date(2026, 10, 18, 14, 0, 0);

    expect(situacaoDaData({ due: "2026-11-17" }, hoje)).toBe("atrasado");
    expect(situacaoDaData({ due: "2026-11-18" }, hoje)).toBe("hoje");
    expect(situacaoDaData({ due: "2026-11-19" }, hoje)).toBe("amanha");
    expect(situacaoDaData({ due: "2026-11-25" }, hoje)).toBe("nenhuma");
    expect(situacaoDaData({ due: "2026-11-10", completed: true }, hoje)).toBe("concluido");
    expect(situacaoDaData({ completed: true }, hoje)).toBe("concluido");
    expect(situacaoDaData(undefined, hoje)).toBe("nenhuma");

    expect(formatarDataCurta("2026-11-05", hoje)).toBe("5 de nov.");
    expect(formatarDataCurta("2025-11-05", hoje)).toBe("5 de nov. de 2025");
  });

  it("tempo relativo em português", () => {
    const agora = new Date(2026, 10, 18, 18, 0, 0);

    expect(tempoRelativo("18/11/2026, 17:59:35", agora)).toBe("agora mesmo");
    expect(tempoRelativo("18/11/2026, 17:55:00", agora)).toBe("há 5 minutos");
    expect(tempoRelativo("18/11/2026 17:59", agora)).toBe("há 1 minuto");
    expect(tempoRelativo("18/11/2026, 15:30:00", agora)).toBe("há 2 horas");
    expect(tempoRelativo("17/11/2026, 17:41:00", agora)).toBe("ontem às 17:41");

    const cincoNov = new Date(2026, 10, 5, 17, 41, 0);
    expect(tempoRelativo(cincoNov.toISOString(), agora)).toBe("5 de nov., 17:41");

    const anoPassado = new Date(2025, 10, 5, 17, 41, 0);
    expect(tempoRelativo(anoPassado.toISOString(), agora)).toBe("5 de nov. de 2025, 17:41");
  });

  it("iniciais e cor do avatar são determinísticas", () => {
    expect(iniciaisDoNome("Maria Clara Souza")).toBe("MC");
    expect(iniciaisDoNome("Ana")).toBe("A");
    expect(iniciaisDoNome("")).toBe("U");
    expect(iniciaisDoNome("   ")).toBe("U");

    const corA1 = corDoAvatar("Lucas Silva");
    const corA2 = corDoAvatar("Lucas Silva");
    expect(corA1).toBe(corA2);
    expect(CORES_AVATAR).toContain(corA1);
  });

  it("filtra entradas de comentário da atividade e preserva wikilinks fora de código", () => {
    const filtradas = filtrarEOrdenarAtividade([
      { id: "1", author: "A", timestamp: "18/11/2026, 10:00:00", action: "comentou: oi" },
      { id: "2", author: "A", timestamp: "18/11/2026, 11:00:00", action: "moveu para Feito" },
      { id: "3", author: "A", timestamp: "18/11/2026, 09:00:00", action: "commented on card" },
    ]);
    expect(filtradas.map((a) => a.id)).toEqual(["2"]);

    expect(
      converterWikilinksParaMarkdown("Veja [[Pasta/Nota|Minha Nota]] e `[[nao-mudar]]`."),
    ).toBe("Veja [Minha Nota](wikilink:Pasta%2FNota) e `[[nao-mudar]]`.");
  });
});
