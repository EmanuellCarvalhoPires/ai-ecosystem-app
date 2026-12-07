import { describe, expect, it } from "vitest";
import { modoDoDitado } from "./BotaoDitado";
import type { EstadoDitado } from "./apiDitado";

function estado(parcial: Partial<EstadoDitado> = {}): EstadoDitado {
  return {
    botoes_visiveis: true,
    handy_caminho_configurado: null,
    handy_encontrado: null,
    sistema_disponivel: true,
    ...parcial,
  };
}

describe("modoDoDitado", () => {
  it("retorna null quando não há estado ou os botões estão desligados", () => {
    expect(modoDoDitado(null)).toBeNull();
    expect(modoDoDitado(estado({ botoes_visiveis: false, handy_encontrado: "C:\\Handy\\handy.exe" }))).toBeNull();
  });

  it("prioriza o Handy quando encontrado no computador", () => {
    expect(modoDoDitado(estado({ handy_encontrado: "C:\\Handy\\handy.exe", sistema_disponivel: true }))).toBe("handy");
    expect(modoDoDitado(estado({ handy_encontrado: "C:\\Handy\\handy.exe", sistema_disponivel: false }))).toBe("handy");
  });

  it("usa o ditado padrão do Windows quando o Handy não foi encontrado", () => {
    expect(modoDoDitado(estado({ handy_encontrado: null, sistema_disponivel: true }))).toBe("sistema");
  });

  it("retorna null quando nem Handy nem ditado do sistema estão disponíveis", () => {
    expect(modoDoDitado(estado({ handy_encontrado: null, sistema_disponivel: false }))).toBeNull();
  });
});
