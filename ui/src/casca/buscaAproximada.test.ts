import { describe, expect, it } from "vitest";
import { normalizarBusca, pontuarAproximado } from "./buscaAproximada";

describe("buscaAproximada", () => {
  it("pontua subsequência", () => {
    expect(pontuarAproximado("Abrir nota", "")).toBe(0);
    const pontos = pontuarAproximado("Abrir nota", "an");
    expect(pontos).not.toBeNull();
    // "a" começa palavra (+10), "n" começa palavra (+10), 5 letras puladas (-5).
    expect(pontos).toBe(15);
  });

  it("sem subsequência devolve null", () => {
    expect(pontuarAproximado("Abrir nota", "xyz")).toBeNull();
    expect(pontuarAproximado("Abrir nota", "ton")).toBeNull();
  });

  it("início de palavra pontua mais", () => {
    const inicio = pontuarAproximado("Abrir nota", "n");
    const meio = pontuarAproximado("Abrir banana", "n");
    expect(inicio).not.toBeNull();
    expect(meio).not.toBeNull();
    expect(inicio as number).toBeGreaterThan(meio as number);
    // Letras seguidas valem mais do que letras espalhadas.
    expect(pontuarAproximado("Abrir nota", "not") as number).toBeGreaterThan(
      pontuarAproximado("Abrir nota", "nta") as number,
    );
  });

  it("ignora acentos e maiúsculas", () => {
    expect(normalizarBusca("Configurações")).toBe("configuracoes");
    expect(pontuarAproximado("Próxima aba", "PROXIMA")).toBe(pontuarAproximado("Proxima aba", "proxima"));
    expect(pontuarAproximado("Próxima aba", "proxima")).not.toBeNull();
  });
});
