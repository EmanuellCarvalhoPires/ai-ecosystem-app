import { describe, expect, it } from "vitest";
import type { ConfigAnimacoes, EventoToolMcp } from "../api";
import { categoriaPilulaAtiva, descreverEventoPilula } from "./PilulaToolsMcp";

const todasLigadas: ConfigAnimacoes = {
  global: true,
  kanban: true,
  busca: true,
  notas: true,
  tool_kanban: true,
  api: true,
  scripts: true,
  outras_tools: true,
};

describe("PilulaToolsMcp", () => {
  it("toggle global desliga todas as categorias de pílula", () => {
    const desligado: ConfigAnimacoes = { ...todasLigadas, global: false };
    expect(categoriaPilulaAtiva(desligado, "busca")).toBe(false);
    expect(categoriaPilulaAtiva(desligado, "notas")).toBe(false);
    expect(categoriaPilulaAtiva(desligado, "kanban")).toBe(false);
    expect(categoriaPilulaAtiva(desligado, "api")).toBe(false);
    expect(categoriaPilulaAtiva(desligado, "scripts")).toBe(false);
    expect(categoriaPilulaAtiva(desligado, "outro")).toBe(false);
  });

  it("permite ativar e desativar cada grupo individualmente", () => {
    const parcial: ConfigAnimacoes = {
      ...todasLigadas,
      busca: false,
      api: false,
    };
    expect(categoriaPilulaAtiva(parcial, "busca")).toBe(false);
    expect(categoriaPilulaAtiva(parcial, "api")).toBe(false);
    expect(categoriaPilulaAtiva(parcial, "notas")).toBe(true);
    expect(categoriaPilulaAtiva(parcial, "kanban")).toBe(true);
    expect(categoriaPilulaAtiva(parcial, "scripts")).toBe(true);
    expect(categoriaPilulaAtiva(parcial, "outro")).toBe(true);
  });

  it("descreve textos por categoria sem vazar campos extras", () => {
    const ev: EventoToolMcp = {
      id: "1",
      fase: "inicio",
      agente: "Antigravity",
      agenteId: "antigravity",
      sessao: "s1",
      tool: "search",
      categoria: "busca",
      resumo: "AIE-21",
    };
    const texto = descreverEventoPilula(ev);
    expect(texto.executando).toBe("Buscando no cofre");
    expect(texto.concluido).toBe("Busca concluída");
    expect(texto.detalhe).toBe("search · AIE-21");
  });
});
