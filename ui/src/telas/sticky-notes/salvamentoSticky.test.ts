import { describe, expect, it } from "vitest";
import { decidirMudancaExterna, rotuloSalvamento, situacaoParaCasca } from "./salvamentoSticky";

describe("indicador de salvamento", () => {
  it("diz o que está acontecendo", () => {
    const iso = new Date(2026, 10, 26, 10, 42).toISOString();
    expect(rotuloSalvamento("salvo", iso)).toBe("Salvo às 10:42");
    expect(rotuloSalvamento("salvo", "lixo")).toBe("Salvo");
    expect(rotuloSalvamento("salvando", iso)).toBe("Salvando…");
    expect(rotuloSalvamento("sujo", iso)).toBe("Alterações não salvas");
    expect(rotuloSalvamento("erro", iso)).toBe("Não foi possível salvar");
    expect(rotuloSalvamento("conflito", iso)).toBe("Salvamento pausado");
  });

  it("traduz a situação para a casca", () => {
    expect(situacaoParaCasca("salvo")).toBe("limpo");
    expect(situacaoParaCasca("erro")).toBe("erro");
    expect(situacaoParaCasca("salvando")).toBe("salvando");
  });
});

describe("nota que chega do disco", () => {
  const base = { versaoConhecida: "v1", versaoDisco: "v2", corpoLocal: "a", corpoDisco: "b", corpoConhecido: "c" };

  it("ignora a versão que já conhecemos", () => {
    expect(decidirMudancaExterna({ ...base, situacao: "salvo", versaoDisco: "v1" })).toBe("ignorar");
  });

  it("ignora quando o texto do disco é igual ao nosso (eco do nosso salvamento)", () => {
    expect(decidirMudancaExterna({ ...base, situacao: "salvando", corpoDisco: "a" })).toBe("ignorar");
  });

  it("ignora quando só mudou algo que não é o texto (cor, arquivada)", () => {
    expect(decidirMudancaExterna({ ...base, situacao: "sujo", corpoDisco: "c" })).toBe("ignorar");
  });

  it("aplica em silêncio quando não há edição pendente", () => {
    expect(decidirMudancaExterna({ ...base, situacao: "salvo" })).toBe("aplicar");
  });

  it("é conflito quando há edição pendente, salvando ou erro", () => {
    expect(decidirMudancaExterna({ ...base, situacao: "sujo" })).toBe("conflito");
    expect(decidirMudancaExterna({ ...base, situacao: "salvando" })).toBe("conflito");
    expect(decidirMudancaExterna({ ...base, situacao: "erro" })).toBe("conflito");
  });
});
